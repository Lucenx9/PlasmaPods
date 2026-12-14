//! One virtual input per explicit request. No profile switches, output nodes,
//! disk buffers, or changes to the default input. All child pipes are private.
use super::{Packet, Phase, framing};
use anyhow::{Context, Result, bail, ensure};
use std::{process::Stdio, time::Instant};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::{mpsc, watch},
    time::{Duration, timeout},
};
use zeroize::{Zeroize, Zeroizing};

type Events = mpsc::Sender<Phase>;
type Packets = mpsc::Receiver<Packet>;

fn source(reusable: bool) -> Result<Child> {
    // pw-cat uses fread on stdin. Disable read-ahead so queued PCM can be
    // discarded on pause without recreating the app's selected source.
    let mut command = if reusable {
        let mut wrapper = Command::new("stdbuf");
        wrapper.args(["-i0", "pw-cat"]);
        wrapper
    } else {
        Command::new("pw-cat")
    };
    Ok(command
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

pub async fn run(
    packets: Packets,
    events: Events,
    protect: Option<bluer::Address>,
    demand: Option<watch::Sender<bool>>,
) -> Result<()> {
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
            serve(packets, events, policy.ready, demand).await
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

async fn serve(
    mut packets: Packets,
    events: Events,
    ready: Phase,
    demand: Option<watch::Sender<bool>>,
) -> Result<()> {
    let mut pw = source(demand.is_some()).context("pw-cat unavailable")?;
    let mut lines = BufReader::new(pw.stderr.take().context("Missing events")?).lines();
    let mut output = pw.stdin.take().context("Missing source")?;
    // Only the state of this child counts. Fail closed on unknown output formats.
    wait_for_consumer(&mut lines, &events, ready)
        .await
        .context("PipeWire source unavailable")?;
    loop {
        tokio::select! {
            biased;
            result = wait_for_transition(&mut lines, "streaming -> paused") => result?,
            result = transfer(&mut output, &mut packets, &events, demand.as_ref()) => return result,
        }
        let Some(demand) = &demand else {
            return Ok(());
        };
        // A short-lived app can leave before the session processes Starting.
        demand.send_replace(false);
        // Keep the source and WirePlumber guard, but drop the decoder and
        // ask the transport to stop before accepting a new consumer.
        events.send(ready).await?;
        discard_pcm(&output).context("Could not clear idle microphone")?;
        wait_for_transition(&mut lines, "paused -> streaming").await?;
    }
}

fn discard_pcm(output: &ChildStdin) -> std::io::Result<()> {
    use std::{io::Read, os::fd::AsRawFd};
    // Open a separate nonblocking reader on our own anonymous pipe. The
    // producer has stopped, and pw-cat must retain its blocking descriptor.
    let reader = tokio::net::unix::pipe::OpenOptions::new()
        .open_receiver(format!("/proc/self/fd/{}", output.as_raw_fd()))?;
    let mut pipe = std::fs::File::from(reader.into_nonblocking_fd()?);
    let mut block = Zeroizing::new([0; 4096]);
    loop {
        match pipe.read(&mut block[..]) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e),
        }
    }
}

async fn wait_for_transition(
    lines: &mut tokio::io::Lines<impl tokio::io::AsyncBufRead + Unpin>,
    expected: &str,
) -> Result<()> {
    while let Some(line) = lines
        .next_line()
        .await
        .context("PipeWire stream read failed")?
    {
        if transition(&line, expected)? {
            return Ok(());
        }
    }
    bail!("PipeWire source closed")
}

fn transition(line: &str, expected: &str) -> Result<bool> {
    match line.strip_prefix("stream state changed ") {
        Some(state) if state == expected => Ok(true),
        Some(_) => bail!("Unexpected PipeWire stream transition"),
        None => Ok(false),
    }
}

async fn wait_for_consumer(
    lines: &mut tokio::io::Lines<impl tokio::io::AsyncBufRead + Unpin>,
    events: &Events,
    phase: Phase,
) -> Result<()> {
    timeout(Duration::from_secs(3), async {
        while let Some(line) = lines.next_line().await? {
            if line == "stream state changed connecting -> paused" {
                return Ok(());
            }
        }
        bail!("Source closed")
    })
    .await??;
    events.send(phase).await?;
    wait_for_transition(lines, "paused -> streaming").await
}

async fn transfer(
    output: &mut ChildStdin,
    packets: &mut Packets,
    events: &Events,
    demand: Option<&watch::Sender<bool>>,
) -> Result<()> {
    let mut ff = decoder().context("FFmpeg unavailable")?;
    let input = ff.stdin.take().context("No decoder input")?;
    let mut pcm = ff.stdout.take().context("No decoder output")?;
    let start = events.reserve().await?;
    // Discard encoded frames queued before the previous STOP.
    while packets.try_recv().is_ok() {}
    if let Some(demand) = demand {
        demand.send_replace(true);
    }
    start.send(Phase::Starting);
    let pump = async {
        let mut block = Zeroizing::new([0; 960]); // 480 mono samples
        let mut queue = Queue(Instant::now());
        {
            // pw-cat blocks on an empty pipe and then cannot report that the
            // app left. Feed silence at the device cadence until audio arrives.
            let first = timeout(Duration::from_secs(3), pcm.read_exact(&mut block[..]));
            tokio::pin!(first);
            let mut tick = tokio::time::interval(Duration::from_micros(7500));
            loop {
                tokio::select! {
                    result = &mut first => {
                        result.context("PCM timeout")?.context("Decoder stopped")?;
                        break;
                    }
                    _ = tick.tick() => write(output, &mut queue, &[0; 960]).await?,
                }
            }
        }
        write(output, &mut queue, &block[..]).await?;
        events.send(Phase::Active).await?;
        loop {
            timeout(Duration::from_secs(1), pcm.read_exact(&mut block[..]))
                .await
                .context("PCM timeout")?
                .context("Decoder stopped")?;
            write(output, &mut queue, &block[..]).await?;
        }
    };
    tokio::select! {
        result = pump => result,
        result = feed(input, packets) => result,
    }
}

// The AirPods and the PipeWire graph run at the same rate, so a late burst
// after a radio stall never drains and would delay the rest of the call.
// ponytail: wall-clock estimate of the PCM queued for pw-cat, assuming the
// graph consumes in real time. Measure the pipe instead if clock drift matters.
const MAX_QUEUE: Duration = Duration::from_millis(80);
const BLOCK: Duration = Duration::from_micros(7500); // 480 samples at 64 kHz

struct Queue(Instant);

impl Queue {
    // Drop the newest block rather than add lasting delay.
    fn admit(&mut self, now: Instant) -> bool {
        if self.0.saturating_duration_since(now) >= MAX_QUEUE {
            return false;
        }
        self.0 = self.0.max(now) + BLOCK;
        true
    }
}

async fn write(output: &mut ChildStdin, queue: &mut Queue, block: &[u8]) -> Result<()> {
    if !queue.admit(Instant::now()) {
        return Ok(());
    }
    timeout(Duration::from_secs(1), output.write_all(block))
        .await
        .context("PipeWire input stalled")?
        .context("PipeWire input closed")
}

async fn feed(mut input: ChildStdin, packets: &mut Packets) -> Result<()> {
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
        let consumer_left = |line: &str| transition(line, "streaming -> paused");
        assert!(consumer_left("stream state changed streaming -> error").is_err());
        assert!(consumer_left("stream state changed streaming -> paused").unwrap());
        assert!(!consumer_left("other output").unwrap());
    }

    #[test]
    fn a_burst_after_a_radio_stall_adds_bounded_delay() {
        let start = Instant::now();
        let at = |ms: f64| start + Duration::from_secs_f64(ms / 1000.0);
        let mut queue = Queue(start);
        assert!((0..100).all(|i| queue.admit(at(f64::from(i) * 7.5))));
        // The radio stalls for 300 ms, then the late blocks arrive at once.
        let late = (0..40).filter(|_| queue.admit(at(1050.0))).count();
        assert_eq!(late, 11);
        assert!((1..100).all(|i| queue.admit(at(1050.0 + f64::from(i) * 7.5))));
    }

    struct Login;
    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Login {
        #[zbus(property)]
        fn preparing_for_sleep(&self) -> bool {
            false
        }
    }

    async fn suspend(bus: &zbus::Connection) -> Result<()> {
        bus.emit_signal(
            None::<&str>,
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "PrepareForSleep",
            &(true,),
        )
        .await?;
        Ok(())
    }

    async fn check_suspend(bus: &zbus::Connection) -> Result<()> {
        let (_input, packets) = mpsc::channel(8);
        let (events, mut rx) = mpsc::channel(4);
        let worker = tokio::spawn(run(packets, events, None, None));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        suspend(bus).await?;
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

    // A linked app reading the virtual source, as a call would.
    async fn consumer() -> Result<Child> {
        let reader = Command::new("pw-cat").args([
            "-r","--raw","--rate=64000","--channels=1","--format=s16","--target=0","-P",
            "{ node.name = MicReader adapter.auto-port-config = { mode = dsp monitor = false position = preserve } }","-"
        ]).stdout(Stdio::piped()).kill_on_drop(true).spawn()?;
        link_consumer().await?;
        Ok(reader)
    }

    async fn capture(reader: &mut Child) -> Result<()> {
        let mut samples = [0; 8192];
        let pcm = reader.stdout.as_mut().context("No samples")?;
        timeout(Duration::from_secs(2), pcm.read_exact(&mut samples)).await??;
        Ok(())
    }

    // Synthetic silent packets at the device cadence of 480 samples per 7.5 ms.
    fn stream(input: mpsc::Sender<Packet>, frames: u32) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut packet = framing::AUDIO.to_vec();
            packet.resize(22, 0);
            packet.extend([0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0]);
            let mut tick = tokio::time::interval(Duration::from_micros(7500));
            for i in 0..frames {
                tick.tick().await;
                packet[22..26].copy_from_slice(&(i * 480).to_le_bytes());
                if input.send(Zeroizing::new(packet.clone())).await.is_err() {
                    break;
                }
            }
        })
    }

    async fn lab() -> Result<zbus::Connection> {
        ensure!(std::env::var("PLASMAPODS_MIC_LAB")? == std::env::var("PIPEWIRE_RUNTIME_DIR")?);
        ensure!(
            std::env::var("DBUS_SYSTEM_BUS_ADDRESS")? == std::env::var("DBUS_SESSION_BUS_ADDRESS")?
        );
        Ok(zbus::connection::Builder::session()
            .name("org.freedesktop.login1")
            .serve_at("/org/freedesktop/login1", Login)
            .build()
            .await?)
    }

    // Run by scripts/mic-lab only. It creates a private server, no session
    // manager, no hardware nodes, and an independent stereo playback route.
    #[tokio::test]
    #[ignore = "requires scripts/mic-lab's isolated PipeWire"]
    async fn private_source() -> Result<()> {
        let bus = lab().await?;
        let (input, packets) = mpsc::channel(8);
        let (events, mut rx) = mpsc::channel(4);
        let worker = tokio::spawn(run(packets, events, None, None));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        assert!(
            timeout(Duration::from_millis(100), rx.recv())
                .await
                .is_err()
        );
        let mut reader = consumer().await?;
        assert_eq!(rx.recv().await, Some(Phase::Starting));
        let feed = stream(input, 800);
        assert_eq!(rx.recv().await, Some(Phase::Active));
        capture(&mut reader).await?;
        reader.kill().await?;
        timeout(Duration::from_secs(2), worker).await???;
        feed.await?;
        check_suspend(&bus).await
    }

    // The source stays available between calls. Run by scripts/mic-lab only.
    #[tokio::test]
    #[ignore = "requires scripts/mic-lab's isolated PipeWire"]
    async fn reusable_source() -> Result<()> {
        let bus = lab().await?;
        let (input, packets) = mpsc::channel(8);
        // Like the session, receive each phase before the next one is sent.
        let (events, mut rx) = mpsc::channel(1);
        let (demand, _) = watch::channel(false);
        let worker = tokio::spawn(run(packets, events, None, Some(demand)));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        // An app can leave before the AirPods send any audio, after the
        // source has started waiting for samples.
        let mut reader = consumer().await?;
        assert_eq!(rx.recv().await, Some(Phase::Starting));
        sleep(Duration::from_millis(300)).await;
        reader.kill().await?;
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        for _ in 0..2 {
            let mut reader = consumer().await?;
            assert_eq!(rx.recv().await, Some(Phase::Starting));
            let feed = stream(input.clone(), 400);
            assert_eq!(rx.recv().await, Some(Phase::Active));
            capture(&mut reader).await?;
            reader.kill().await?;
            assert_eq!(rx.recv().await, Some(Phase::Ready));
            feed.abort();
        }
        suspend(&bus).await?;
        timeout(Duration::from_secs(2), worker).await???;
        Ok(())
    }
}
