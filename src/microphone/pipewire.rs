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
        let mut block = Zeroizing::new([0; BLOCK]);
        let mut limit = Duration::from_secs(3);
        let mut last = Instant::now();
        let mut admitted = Instant::now();
        let mut tick = tokio::time::interval(CADENCE);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            {
                let next = timeout(limit, pcm.read_exact(&mut block[..]));
                tokio::pin!(next);
                loop {
                    tokio::select! {
                        biased;
                        result = &mut next => {
                            result.context("PCM timeout")?.context("Decoder stopped")?;
                            break;
                        }
                        // pw-cat blocks on an empty pipe and then cannot report
                        // that the app left. Fill gaps in the audio with silence
                        // without displacing audio that is still queued.
                        _ = tick.tick() => if last.elapsed() >= GAP && queued(output)? < BLOCK as u64 {
                            write(output, &[0; BLOCK], &mut admitted).await?;
                        },
                    }
                }
            }
            last = Instant::now();
            write(output, &block[..], &mut admitted).await?;
            if limit > Duration::from_secs(1) {
                events.send(Phase::Active).await?;
                limit = Duration::from_secs(1);
            }
        }
    };
    tokio::select! {
        result = pump => result,
        result = feed(input, packets) => result,
    }
}

const BLOCK: usize = 960; // 480 mono samples at 64 kHz
const CADENCE: Duration = Duration::from_micros(7500);
// Longer than the 15 ms between two-unit packets, with room for jitter.
const GAP: Duration = Duration::from_millis(40);
// The AirPods and the PipeWire graph run at the same rate, so audio that
// arrives late after a radio stall, or piles up while the graph stalls,
// would otherwise delay the rest of the call. 80 ms of PCM.
const MAX_QUEUE: u64 = 10 * BLOCK as u64 + 640;
const STALL: Duration = Duration::from_secs(1);

// Bytes still in the pipe. pw-cat's own read-ahead is not counted.
fn queued(output: &impl std::os::fd::AsFd) -> Result<u64> {
    rustix::io::ioctl_fionread(output).context("PipeWire input unavailable")
}

async fn write(
    output: &mut (impl tokio::io::AsyncWrite + std::os::fd::AsFd + Unpin),
    block: &[u8],
    admitted: &mut Instant,
) -> Result<()> {
    if queued(output)? + block.len() as u64 > MAX_QUEUE {
        // Dropping late audio is fine; a reader that never catches up is not.
        ensure!(admitted.elapsed() < STALL, "PipeWire input stalled");
        return Ok(());
    }
    *admitted = Instant::now();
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

    #[tokio::test]
    async fn late_audio_beyond_80_ms_is_dropped() -> Result<()> {
        // Nothing reads: a stalled graph, or a burst after a radio stall.
        let (mut tx, mut rx) = tokio::net::unix::pipe::pipe()?;
        // The default size can be smaller once per-user pipe limits are reached.
        if rustix::pipe::fcntl_setpipe_size(&tx, 16 * 1024).is_err() {
            eprintln!("skipped: cannot size the pipe for 80 ms of audio");
            return Ok(());
        }
        let mut admitted = Instant::now();
        for _ in 0..40 {
            write(&mut tx, &[1; BLOCK], &mut admitted).await?;
        }
        assert_eq!(queued(&rx)?, 10 * BLOCK as u64);
        // A short stall recovers once the reader catches up.
        let mut drained = [0; BLOCK];
        rx.read_exact(&mut drained).await?;
        write(&mut tx, &[1; BLOCK], &mut admitted).await?;
        assert_eq!(queued(&rx)?, 10 * BLOCK as u64);
        // A reader that stays stalled ends the capture.
        admitted -= STALL;
        let stalled = write(&mut tx, &[1; BLOCK], &mut admitted).await;
        assert!(stalled.unwrap_err().to_string().contains("stalled"));
        Ok(())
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
        // The second app leaves during a gap in the audio.
        for frames in [400, 40] {
            let mut reader = consumer().await?;
            assert_eq!(rx.recv().await, Some(Phase::Starting));
            let mut feed = stream(input.clone(), frames);
            assert_eq!(rx.recv().await, Some(Phase::Active));
            capture(&mut reader).await?;
            if frames == 40 {
                (&mut feed).await?;
                sleep(Duration::from_millis(300)).await;
            }
            reader.kill().await?;
            assert_eq!(rx.recv().await, Some(Phase::Ready));
            feed.abort();
        }
        suspend(&bus).await?;
        timeout(Duration::from_secs(2), worker).await???;
        Ok(())
    }
}
