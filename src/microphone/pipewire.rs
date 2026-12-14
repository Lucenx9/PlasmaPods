//! One virtual input per explicit request. No profile switches, output nodes,
//! disk buffers, or changes to the default input. All child pipes are private.
use super::{Packet, Phase, framing};
use anyhow::{Context, Result, bail, ensure};
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::mpsc,
    time::{Duration, timeout},
};
use zeroize::{Zeroize, Zeroizing};

type Events = mpsc::Sender<Phase>;
type Packets = mpsc::Receiver<Packet>;

fn source() -> Result<Child> {
    Ok(Command::new("pw-cat")
        .args([
            "-p",
            "-v",
            "--raw",
            "--format=s16",
            "--channels=1",
            "--rate=64000",
            "--latency=20ms",
            "--target=0",
            "-P",
            r#"{ media.class = Audio/Source node.virtual = true node.name = PlasmaPods_HD
              node.description = "PlasmaPods HD" priority.session = 1
              adapter.auto-port-config = { mode = dsp monitor = false position = preserve } }"#,
            "-",
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .spawn()?)
}

fn decoder() -> Result<Child> {
    Ok(Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-xerror",
            "-protocol_whitelist",
            "pipe",
            "-f",
            "flv",
            "-probesize",
            "32",
            "-analyzeduration",
            "1",
            "-i",
            "pipe:0",
            "-map",
            "0:a:0",
            "-af",
            "asetrate=64000",
            "-ac",
            "1",
            "-f",
            "s16le",
            "-flush_packets",
            "1",
            "pipe:1",
        ])
        .env_remove("FFREPORT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?)
}

pub async fn run(packets: Packets, events: Events, protect: Option<bluer::Address>) -> Result<()> {
    use futures_util::StreamExt;
    let mut sleep = timeout(Duration::from_secs(3), sleep_signals())
        .await
        .context("logind timeout")?
        .context("logind unavailable")?;
    tokio::select! {
        biased;
        _ = sleep.next() => Ok(()),
        result = async {
            let policy = super::autoswitch::acquire(protect).await;
            serve(packets, events, policy.ready).await
        } => result,
    }
}

async fn sleep_signals() -> Result<zbus::proxy::SignalStream<'static>> {
    let bus = zbus::Connection::system().await?;
    let manager = zbus::Proxy::new(
        &bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let sleep = manager.receive_signal("PrepareForSleep").await?;
    ensure!(!manager.get_property::<bool>("PreparingForSleep").await?);
    Ok(sleep)
}

async fn serve(packets: Packets, events: Events, ready: Phase) -> Result<()> {
    let mut pw = source().context("pw-cat unavailable")?;
    let mut lines = BufReader::new(pw.stderr.take().context("Missing events")?).lines();
    let output = pw.stdin.take().context("Missing source")?;
    // Only the state of this child counts. Fail closed on unknown output formats.
    wait_for_consumer(&mut lines, &events, ready)
        .await
        .context("PipeWire source unavailable")?;
    tokio::select! {
        result = transfer(output, packets, events) => result,
        result = async {
            while let Some(line) = lines.next_line().await.context("PipeWire stream read failed")? {
                if consumer_left(&line)? {
                    return Ok(());
                }
            }
            bail!("PipeWire source closed")
        } => result,
    }
}

fn consumer_left(line: &str) -> Result<bool> {
    match line.strip_prefix("stream state changed ") {
        Some("streaming -> paused") => Ok(true),
        Some(_) => bail!("Unexpected PipeWire stream transition"),
        None => Ok(false),
    }
}

async fn wait_for_consumer(
    lines: &mut tokio::io::Lines<impl tokio::io::AsyncBufRead + Unpin>,
    events: &Events,
    phase: Phase,
) -> Result<()> {
    let mut attached = false;
    let ready = tokio::time::sleep(Duration::from_secs(3));
    tokio::pin!(ready);
    loop {
        tokio::select! {
            _ = &mut ready, if !attached => bail!("Source unavailable"),
            line = lines.next_line() => match line?.context("Source closed")?.as_str() {
                "stream state changed connecting -> paused" => {
                    attached = true;
                    events.send(phase).await?;
                }
                "stream state changed paused -> streaming" if attached => return Ok(()),
                line if attached && line.starts_with("stream state changed ") => bail!("PipeWire source failed"),
                _ => {}
            }
        }
    }
}

async fn transfer(mut output: ChildStdin, packets: Packets, events: Events) -> Result<()> {
    let mut ff = decoder().context("FFmpeg unavailable")?;
    let input = ff.stdin.take().context("No decoder input")?;
    let mut pcm = ff.stdout.take().context("No decoder output")?;
    events.send(Phase::Starting).await?;
    let pump = async {
        let mut block = Zeroizing::new([0; 960]); // 480 mono samples
        let mut first = true;
        loop {
            let limit = Duration::from_secs(if first { 3 } else { 1 });
            timeout(limit, pcm.read_exact(&mut block[..]))
                .await
                .context("PCM timeout")?
                .context("Decoder stopped")?;
            timeout(Duration::from_secs(1), output.write_all(&block[..]))
                .await
                .context("PipeWire input stalled")?
                .context("PipeWire input closed")?;
            if first {
                events.send(Phase::Active).await?;
                first = false;
            }
        }
    };
    tokio::select! {
        result = pump => result,
        result = feed(input, packets) => result,
    }
}

async fn feed(mut input: ChildStdin, mut packets: Packets) -> Result<()> {
    let mut data = Zeroizing::new(Vec::new());
    framing::header(&mut *data)?;
    let mut index = 0;
    while let Some(packet) = packets.recv().await {
        let units = framing::units(&packet).context("Malformed audio")?;
        for unit in units {
            framing::frame(&mut *data, index, unit)?;
            index += 1;
        }
        input
            .write_all(&data)
            .await
            .context("Decoder input closed")?;
        data.zeroize();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::sleep;

    #[tokio::test]
    async fn pipewire_faults_are_not_normal_client_exits() {
        let transitions = b"stream state changed connecting -> paused\nstream state changed paused -> error\nstream state changed paused -> streaming\n";
        let (events, mut rx) = mpsc::channel(4);
        assert!(
            wait_for_consumer(&mut transitions.as_slice().lines(), &events, Phase::Ready)
                .await
                .is_err()
        );
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        assert!(consumer_left("stream state changed streaming -> error").is_err());
        assert!(consumer_left("stream state changed streaming -> paused").unwrap());
        assert!(!consumer_left("other output").unwrap());
    }

    struct Login;
    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Login {
        #[zbus(property)]
        fn preparing_for_sleep(&self) -> bool {
            false
        }
    }

    async fn check_suspend(bus: &zbus::Connection) -> Result<()> {
        let (_input, packets) = mpsc::channel(8);
        let (events, mut rx) = mpsc::channel(4);
        let worker = tokio::spawn(run(packets, events, None));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        bus.emit_signal(
            None::<&str>,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            &(true,),
        )
        .await?;
        timeout(Duration::from_secs(2), worker).await???;
        Ok(())
    }

    async fn link_consumer() -> Result<()> {
        timeout(Duration::from_secs(2), async {
            loop {
                let status = Command::new("pw-link")
                    .args(["PlasmaPods_HD:capture_MONO", "MicReader:input_MONO"])
                    .stderr(Stdio::null())
                    .status()
                    .await
                    .unwrap();
                if status.success() {
                    break;
                }
                sleep(Duration::from_millis(30)).await;
            }
        })
        .await?;
        Ok(())
    }

    // Run by scripts/mic-lab only. It creates a private server, no session
    // manager, no hardware nodes, and an independent stereo playback route.
    #[tokio::test]
    #[ignore = "requires scripts/mic-lab's isolated PipeWire"]
    async fn private_source() -> Result<()> {
        ensure!(std::env::var("PLASMAPODS_MIC_LAB")? == std::env::var("PIPEWIRE_RUNTIME_DIR")?);
        ensure!(
            std::env::var("DBUS_SYSTEM_BUS_ADDRESS")? == std::env::var("DBUS_SESSION_BUS_ADDRESS")?
        );
        let bus = zbus::connection::Builder::session()
            .name("org.freedesktop.login1")
            .serve_at("/org/freedesktop/login1", Login)
            .build()
            .await?;
        let (input, packets) = mpsc::channel(8);
        let (events, mut rx) = mpsc::channel(4);
        let worker = tokio::spawn(run(packets, events, None));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        assert!(
            timeout(Duration::from_millis(100), rx.recv())
                .await
                .is_err()
        );
        let mut consumer = Command::new("pw-cat").args([
            "-r","--raw","--rate=64000","--channels=1","--format=s16","--target=0","-P",
            "{ node.name = MicReader adapter.auto-port-config = { mode = dsp monitor = false position = preserve } }","-"
        ]).stdout(Stdio::piped()).kill_on_drop(true).spawn()?;
        link_consumer().await?;
        assert_eq!(rx.recv().await, Some(Phase::Starting));
        let mut packet = framing::AUDIO.to_vec();
        packet.resize(22, 0);
        packet.extend([0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0]);
        let feed = tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_micros(7500));
            for i in 0..800u32 {
                tick.tick().await;
                packet[22..26].copy_from_slice(&(i * 480).to_le_bytes());
                if input.send(Zeroizing::new(packet.clone())).await.is_err() {
                    break;
                }
            }
        });
        assert_eq!(rx.recv().await, Some(Phase::Active));
        let mut samples = [0; 8192];
        timeout(
            Duration::from_secs(2),
            consumer.stdout.take().unwrap().read_exact(&mut samples),
        )
        .await??;
        consumer.kill().await?;
        timeout(Duration::from_secs(2), worker).await???;
        feed.await?;
        check_suspend(&bus).await
    }
}
