//! One virtual input per explicit request. No profile switches, output nodes,
//! disk buffers, or changes to the default input. All child pipes are private.
mod losses;
mod playout;
use super::{
    Demand, Packet, Phase, framing,
    mute::{self, Mute},
};
use anyhow::{Context, Result, bail, ensure};
use losses::Losses;
use playout::Playout;
use std::{process::Stdio, sync::Arc, time::Instant};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::{Notify, mpsc, watch},
    time::{Duration, timeout},
};
use zeroize::{Zeroize, Zeroizing};

type Events = mpsc::Sender<Phase>;
type Packets = mpsc::Receiver<Packet>;

// The stable node name lets WirePlumber find the input again if the user made it
// the default. The label starts with the pair's name, which can be any text. SPA-JSON
// reads a quoted JSON string, but some versions reject control characters in it.
fn properties(pair: &str) -> String {
    let pair: String = pair.chars().filter(|c| !c.is_control()).take(64).collect();
    let label = serde_json::Value::from(format!("{} (PlasmaPods HD)", pair.trim()).trim_start());
    format!(
        "{{ media.class = Audio/Source node.virtual = true node.name = PlasmaPods_HD
          node.description = {label} node.link-group = PlasmaPods_HD priority.session = 1
          adapter.auto-port-config = {{ mode = dsp monitor = false position = preserve }} }}"
    )
}

fn source(reusable: bool, pair: &str) -> Result<Child> {
    // pw-cat uses fread on stdin. Disable read-ahead so queued PCM can be
    // discarded on pause without recreating the app's selected source.
    let mut command = if reusable {
        let mut wrapper = Command::new("stdbuf");
        wrapper.args(["-i0", "pw-cat"]);
        wrapper
    } else {
        Command::new("pw-cat")
    };
    // On PipeWire 1.6 a shared driver can keep an unlinked leaf running.
    // A dedicated link group lets the source pause when the last reader leaves.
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
            &properties(pair),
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
    capture: Capture,
) -> Result<Phase> {
    let sleep = timeout(Duration::from_secs(3), sleep_signals())
        .await
        .context("logind timeout")?
        .context("logind unavailable")?;
    tokio::select! {
        biased;
        result = wait_for_sleep(sleep) => result.map(|()| Phase::Off),
        result = async {
            let policy = super::autoswitch::acquire(protect).await;
            serve(packets, events, policy.ready, capture).await
        } => result,
    }
}

async fn wait_for_sleep(
    mut signals: impl futures_util::Stream<Item = zbus::Message> + Unpin,
) -> Result<()> {
    use futures_util::StreamExt;
    while let Some(signal) = signals.next().await {
        let starting = signal.body().deserialize::<bool>()?;
        if starting {
            return Ok(());
        }
    }
    bail!("logind unavailable")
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
    mut capture: Capture,
) -> Result<Phase> {
    let mut pw = source(capture.demand.is_some(), &capture.pair).context("pw-cat unavailable")?;
    let mut lines = BufReader::new(pw.stderr.take().context("Missing events")?).lines();
    let mut output = pw.stdin.take().context("Missing source")?;
    // Only the state of this child counts. Fail closed on unknown output formats.
    wait_for_consumer(&mut lines, &events, ready)
        .await
        .context("PipeWire source unavailable")?;
    capture.mute.opened();
    let mut retrying = false;
    loop {
        retrying = tokio::select! {
            biased;
            result = wait_for_transition(&mut lines, "streaming -> paused") => {
                result?;
                capture.mute.closed();
                false
            }
            result = async {
                let start = async {
                    if retrying {
                        // A busy session sends STOP only once it receives the last phase.
                        let _ = events.reserve().await;
                        tokio::time::sleep(super::STOP_SETTLE).await;
                    }
                    // The AirPods send no audio while neither one is worn.
                    let _ = capture.unworn.wait_for(|unworn| !unworn).await;
                };
                feed_silence(&mut output, start).await?;
                transfer(&mut output, &mut packets, &events, &mut capture).await
            } => {
                match result? {
                    Phase::NoAudio if capture.take_retry() => {
                        eprintln!("HD microphone: keeping the input ready to request audio again");
                        true
                    }
                    phase => return Ok(phase),
                }
            }
        };
        let Some(demand) = &capture.demand else {
            return Ok(Phase::Off);
        };
        // A short-lived app can leave before the session processes Starting.
        demand.send_replace(None);
        // Sending waits for a busy session, and a new app can start reading
        // meanwhile. Discard first so it cannot hear the previous call.
        discard_pcm(&output).context("Could not clear idle microphone")?;
        // Keep the source and WirePlumber guard, but drop the decoder and
        // ask the transport to stop before accepting a new consumer.
        events.send(ready).await?;
        if !retrying {
            wait_for_transition(&mut lines, "paused -> streaming").await?;
            capture.mute.opened();
        }
    }
}

fn discard_pcm(output: &ChildStdin) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    // Open a separate nonblocking reader on our own anonymous pipe. The
    // producer has stopped, and pw-cat must retain its blocking descriptor.
    let reader = tokio::net::unix::pipe::OpenOptions::new()
        .open_receiver(format!("/proc/self/fd/{}", output.as_raw_fd()))?;
    discard_available(std::fs::File::from(reader.into_nonblocking_fd()?))
}

fn discard_available(mut pipe: impl std::io::Read) -> std::io::Result<()> {
    let mut block = Zeroizing::new([0; 4096]);
    loop {
        match pipe.read(&mut block[..]) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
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

pub struct Capture {
    pair: String,
    demand: Option<watch::Sender<Demand>>,
    unworn: watch::Receiver<bool>,
    mute: Mute,
    can_retry: bool,
}

impl Capture {
    /// Without a demand channel the source serves a single call.
    pub fn new(
        pair: String,
        demand: Option<watch::Sender<Demand>>,
        unworn: watch::Receiver<bool>,
        mute: Mute,
    ) -> Self {
        Self {
            pair,
            demand,
            unworn,
            mute,
            can_retry: false,
        }
    }

    // `serve` waits for an AirPod to be worn, so any change since then explains the
    // silence, even if one is back in. A source for a single call cannot wait again.
    fn removed(&self) -> bool {
        self.demand.is_some() && self.unworn.has_changed().unwrap_or(false)
    }

    // Without a removal, the decoder must have requested audio, and a source that
    // worked before can retry once.
    fn take_retry(&mut self) -> bool {
        self.removed()
            || self.demand.as_ref().is_some_and(|d| d.borrow().is_some())
                && std::mem::take(&mut self.can_retry)
    }
}

// pw-cat blocks until each read completes. Keep it supplied so that a
// departing reader can still pause it and cancel the wait.
async fn feed_silence(output: &mut ChildStdin, until: impl Future<Output = ()>) -> Result<()> {
    let mut playout = Playout::new(Instant::now());
    let mut admitted = Instant::now();
    let mut tick = tokio::time::interval(CADENCE);
    tokio::pin!(until);
    loop {
        tokio::select! {
            biased;
            () = &mut until => return Ok(()),
            _ = tick.tick() => drain(output, &mut playout, &mut admitted).await?,
        }
    }
}

async fn transfer(
    output: &mut ChildStdin,
    packets: &mut Packets,
    events: &Events,
    capture: &mut Capture,
) -> Result<Phase> {
    let mut ff = decoder().context("FFmpeg unavailable")?;
    let input = ff.stdin.take().context("No decoder input")?;
    let mut pcm = ff.stdout.take().context("No decoder output")?;
    let mut units_sent = None;
    let mut decoded = false;
    let mut start = capture.demand.as_ref().map(|_| Arc::<Notify>::default());
    let request = capture.demand.as_ref().zip(start.clone());
    let unworn = capture.unworn.clone();
    // The decoder returns one block for each unit, in order.
    let (tagged, mut tags) = mpsc::unbounded_channel();
    let pump = async {
        let mut block = Zeroizing::new([0; BLOCK]);
        let mut playout = Playout::new(Instant::now());
        let mut admitted = Instant::now();
        let mut tick = tokio::time::interval(CADENCE);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            {
                let next = read_block(&mut pcm, &mut block[..], start.take(), &unworn);
                tokio::pin!(next);
                loop {
                    tokio::select! {
                        biased;
                        result = &mut next => {
                            let Some(read) = result else {
                                return Ok(Phase::NoAudio);
                            };
                            read.context("Decoder stopped")?;
                            break;
                        }
                        _ = tick.tick() => {
                            playout.set_mute(capture.mute.changes());
                            drain(output, &mut playout, &mut admitted).await?;
                        }
                    }
                }
            }
            let first = !std::mem::replace(&mut decoded, true);
            let (waiting, now) = (queued(output)?, Instant::now());
            playout.set_mute(capture.mute.changes());
            let tag = tags.try_recv().unwrap_or(Tag::UNKNOWN);
            if !playout.push_decoded((&block, tag), waiting, now) {
                // Do not add silence before the voice that follows.
                continue;
            }
            drain(output, &mut playout, &mut admitted).await?;
            if first {
                capture.can_retry = true;
                events.send(Phase::Active).await?;
            }
        }
    };
    let feed = async {
        let input = prepare(input, packets, events, request).await?;
        send_frames(input, packets, &tagged, units_sent.insert(0)).await
    };
    let result = tokio::select! {
        result = pump => result,
        result = feed => result.map(|()| Phase::Off),
    };
    // Silence after a removal is not a failure to diagnose.
    if !matches!(result, Ok(Phase::NoAudio)) || !capture.removed() {
        report_startup(&result, units_sent, decoded);
    }
    result
}

// None without audio in time, or if both AirPods come out before START.
async fn read_block(
    pcm: &mut (impl tokio::io::AsyncRead + Unpin),
    block: &mut [u8],
    start: Option<Arc<Notify>>,
    unworn: &watch::Receiver<bool>,
) -> Option<std::io::Result<usize>> {
    let read = pcm.read_exact(block);
    tokio::pin!(read);
    if let Some(started) = start {
        let mut unworn = unworn.clone();
        let wait = async {
            tokio::select! {
                biased;
                result = &mut read => Some(Some(result)),
                () = started.notified() => None,
                Ok(()) = unworn.changed() => Some(None),
            }
        };
        match timeout(START_TIMEOUT, wait).await {
            Ok(Some(result)) => return result,
            Ok(None) => {}
            Err(_) => return None,
        }
    }
    timeout(PCM_TIMEOUT, read).await.ok()
}

fn report_startup(result: &Result<Phase>, units_sent: Option<u64>, decoded: bool) {
    let first = if decoded { "yes" } else { "no" };
    match (result, units_sent) {
        (Ok(Phase::NoAudio), None) => {
            eprintln!("HD microphone: Decoder startup timeout (first PCM=no)")
        }
        (Ok(Phase::NoAudio), Some(n)) => {
            eprintln!("HD microphone: PCM timeout (AAC units sent={n}, first PCM={first})")
        }
        (Err(_), Some(n)) if !decoded => {
            eprintln!("HD microphone startup: AAC units sent={n}, first PCM=no")
        }
        _ => {}
    }
}

const BLOCK: usize = 960; // 480 mono samples at 64 kHz
const CADENCE: Duration = Duration::from_micros(7500);
// A radio gap can outlast a second while PipeWire is still consuming silence.
const PCM_TIMEOUT: Duration = Duration::from_secs(3);
// Allow for decoder startup, both two-second pactl calls and START.
const START_TIMEOUT: Duration = Duration::from_secs(6);
const STALL: Duration = Duration::from_secs(1);

// Bytes still in the pipe. pw-cat's own read-ahead is not counted.
fn queued(output: &impl std::os::fd::AsFd) -> Result<u64> {
    rustix::io::ioctl_fionread(output).context("Audio pipe unavailable")
}

async fn drain(
    output: &mut (impl tokio::io::AsyncWrite + std::os::fd::AsFd + Unpin),
    playout: &mut Playout,
    admitted: &mut Instant,
) -> Result<()> {
    let now = Instant::now();
    let mut waiting = queued(output)?;
    while let Some(mut pcm) = playout.next(waiting, now) {
        raise_voice(&mut pcm);
        timeout(STALL, output.write_all(&pcm))
            .await
            .context("PipeWire input stalled")?
            .context("PipeWire input closed")?;
        waiting += pcm.len() as u64;
        *admitted = Instant::now();
    }
    ensure!(admitted.elapsed() < STALL, "PipeWire input stalled");
    Ok(())
}

// Apply once, after clock correction and fades. No history or look-ahead
// across a mute or a call boundary. Levels are in signed 16-bit sample units.
fn raise_voice(pcm: &mut [u8]) {
    const GAIN: f32 = 5.011_872; // +14 dB
    const KNEE: f32 = 16_423.0; // -6 dBFS
    const ROOM: f32 = 23_198.0 - KNEE; // leave 3 dB for resampling
    for pair in pcm.as_chunks_mut::<2>().0 {
        let raised = f32::from(i16::from_le_bytes(*pair)) * GAIN;
        let excess = (raised.abs() - KNEE).max(0.0);
        // Unity slope at the knee, tending smoothly to the ceiling.
        let limited = raised.abs().min(KNEE) + ROOM * excess / (ROOM + excess);
        *pair = (limited.copysign(raised).round() as i16).to_le_bytes();
    }
}

async fn prepare<W: tokio::io::AsyncWrite + std::os::fd::AsFd + Unpin>(
    mut input: W,
    packets: &mut Packets,
    events: &Events,
    request: Option<(&watch::Sender<Demand>, Arc<Notify>)>,
) -> Result<W> {
    // A cold FFmpeg can take longer to start than the playout queue can hold.
    // Send only the FLV header until FFmpeg reads it. The PCM pump keeps
    // pw-cat supplied with silence and bounds this wait with its first timeout.
    let mut header = Vec::new();
    framing::header(&mut header)?;
    input
        .write_all(&header)
        .await
        .context("Decoder input closed")?;
    while queued(&input)? > 0 {
        tokio::time::sleep(CADENCE).await;
    }

    let start = events.reserve().await?;
    // Discard encoded frames queued before the previous STOP.
    while packets.try_recv().is_ok() {}
    if let Some((demand, started)) = request {
        demand.send_replace(Some(started));
    }
    start.send(Phase::Starting);

    Ok(input)
}

// Goes around the decoder with each unit.
struct Tag {
    repeat: bool,
    // The changes to the mute when its packet arrived.
    mute: u64,
}

impl Tag {
    // Without a tag nobody knows when it was said, so it stays silent.
    const UNKNOWN: Self = Self {
        repeat: false,
        mute: u64::MAX,
    };
}

// A unit's length is one byte. The FLV tag around it adds 17.
const LONGEST_FRAME: usize = 255 + 17;

async fn send_frames(
    mut input: impl tokio::io::AsyncWrite + Unpin,
    packets: &mut Packets,
    tagged: &mpsc::UnboundedSender<Tag>,
    units_sent: &mut u64,
) -> Result<()> {
    let mut data = Zeroizing::new(Vec::new());
    let mut index = 0;
    let mut losses = Losses::default();
    let mut mute = 0;
    while let Some(packet) = packets.recv().await {
        if packet.mute != mute {
            // A repeat must not bring back what was said before the change.
            mute = packet.mute;
            losses.forget();
        }
        let units = framing::units(&packet.audio).context("Malformed audio")?;
        let (last, times) = losses.before(&units);
        // Growing the buffer later would leave voice behind in the old one.
        data.reserve((times + units.len()) * LONGEST_FRAME);
        let repeats = std::iter::repeat_n(&last[..], times);
        for unit in repeats.chain(units.iter().map(|(_, unit)| *unit)) {
            framing::frame(&mut *data, index, unit)?;
            index += 1;
        }
        for unit in 0..times + units.len() {
            let _ = tagged.send(Tag {
                repeat: unit < times,
                mute,
            });
        }
        input
            .write_all(&data)
            .await
            .context("Decoder input closed")?;
        losses.units += units.len();
        losses.repeats += times;
        *units_sent += (times + units.len()) as u64;
        data.zeroize();
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/common/microphone_idle.rs"]
mod microphone_idle;

#[cfg(test)]
#[path = "../../tests/common/microphone_sleep.rs"]
mod microphone_sleep;

#[path = "../../tests/common"]
#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::sleep;

    mod microphone_gap;

    const NAME: &str = r#"Ada's "Pods" { a = \ }"#;
    // The label drops control characters, which PipeWire can reject, and extra length.
    const LABEL: &str = r#"Ada's "Pods" { a = \ } (PlasmaPods HD)"#;

    #[test]
    fn the_input_is_labelled_with_the_quoted_pair_name() {
        let properties = properties(&format!("{NAME}\u{7f}\n\0"));
        let label = properties.split_once("node.description = ").unwrap().1;
        let mut values = serde_json::Deserializer::from_str(label).into_iter::<String>();
        assert_eq!(values.next().unwrap().unwrap(), LABEL);
        // BlueZ accepts a name made only of spaces.
        for (name, label) in [
            (" \n", "(PlasmaPods HD)"),
            (" Buds ", "Buds (PlasmaPods HD)"),
        ] {
            let properties = super::properties(name);
            assert!(
                properties.contains(&format!("description = \"{label}\"")),
                "{properties}"
            );
        }
        assert!(super::properties(&"é".repeat(200_000)).len() < 1000);
        assert!(properties.contains("node.name = PlasmaPods_HD\n"));
    }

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

    // Bytes requested by pw-cat 1.4.2 for four 512-frame reads at 48 kHz
    // from the 64 kHz mono s16 pipe, including resampler startup.
    const READS_48_KHZ: [usize; 4] = [1444, 1366, 1366, 1364];

    #[tokio::test]
    async fn capture_waits_for_the_decoder_to_read_the_header() -> Result<()> {
        let (input, mut decoder) = tokio::net::unix::pipe::pipe()?;
        let (events, mut phases) = mpsc::channel(1);
        let (demand, requested) = watch::channel(None);
        let (sender, mut packets) = mpsc::channel(1);
        let mut header = Vec::new();
        framing::header(&mut header)?;
        let reader = async {
            let mut bytes = vec![0; header.len()];
            let last = bytes.len() - 1;
            tokio::select! {
                phase = phases.recv() => panic!("early capture request: {phase:?}"),
                result = decoder.read_exact(&mut bytes[..last]) => result?,
            };
            // Leave one byte in the pipe across multiple readiness checks.
            assert!(timeout(CADENCE * 3, phases.recv()).await.is_err());
            assert!(requested.borrow().is_none());
            stream(sender.clone(), 1).await?; // Left over from the previous call.
            decoder.read_exact(&mut bytes[last..]).await?;
            assert_eq!(bytes, header);
            assert_eq!(phases.recv().await, Some(Phase::Starting));
            assert!(requested.borrow().is_some());
            stream(sender, 1).await?;

            // Only the new call's first tag should follow the header.
            let mut expected = Vec::new();
            framing::frame(&mut expected, 0, &[0; 6])?;
            let mut received = Vec::new();
            decoder.read_to_end(&mut received).await?;
            assert_eq!(received, expected);
            Ok::<_, anyhow::Error>(())
        };
        let feed = async {
            let request = Some((&demand, Arc::default()));
            let input = prepare(input, &mut packets, &events, request).await?;
            send_frames(input, &mut packets, &mpsc::unbounded_channel().0, &mut 0).await
        };
        timeout(Duration::from_secs(1), async {
            tokio::try_join!(feed, reader)
        })
        .await??;
        Ok(())
    }

    #[tokio::test]
    async fn hd_voice_is_louder_with_headroom_for_peaks() -> Result<()> {
        let (mut tx, mut rx) = tokio::net::unix::pipe::pipe()?;
        let mut now = Instant::now();
        let mut audio = Playout::new(now);
        let mut block = [0; BLOCK];
        let levels = [0i16, 1000, -1000, 3200, 4000, 8000, i16::MAX, i16::MIN];
        for (out, level) in block.chunks_exact_mut(2).rev().zip(levels) {
            out.copy_from_slice(&level.to_le_bytes());
        }
        for _ in 0..16 {
            audio.push(&block, 0, now);
        }
        drain(&mut tx, &mut audio, &mut now).await?;
        rx.read_exact(&mut block).await?;
        let mut heard = block
            .rchunks_exact(2)
            .map(|p| i16::from_le_bytes([p[0], p[1]]));
        let [zero, positive, negative, low, middle, high, peak, trough] =
            std::array::from_fn(|_| heard.next().unwrap());
        assert_eq!([zero, positive, negative, low], [0, 5012, -5012, 16038]);
        assert!(low < middle && middle < high && high < peak);
        assert_eq!(middle, 18784); // just above the knee
        assert!((22000..=23198).contains(&peak));
        assert_eq!(trough, -peak);
        Ok(())
    }

    #[tokio::test]
    async fn graph_reads_continue_while_the_producer_is_delayed() -> Result<()> {
        let (mut tx, rx) = tokio::net::unix::pipe::pipe()?;
        let mut admitted = Instant::now();
        let mut audio = Playout::new(admitted);
        for _ in 0..16 {
            audio.push(&[1; BLOCK], 0, admitted);
        }
        drain(&mut tx, &mut audio, &mut admitted).await?;
        // Four 512-frame reads at 48 kHz can fall in a 42 ms scheduling gap.
        for n in READS_48_KHZ {
            let mut chunk = vec![0; n];
            assert_eq!(rustix::io::read(&rx, &mut chunk[..])?, n);
            assert_eq!(chunk[n - 1], 5); // high byte of 257 at +14 dB
        }
        Ok(())
    }

    #[tokio::test]
    async fn priming_keeps_a_full_graph_read_available() -> Result<()> {
        let (mut tx, rx) = tokio::net::unix::pipe::pipe()?;
        let mut admitted = Instant::now();
        let mut audio = Playout::new(admitted);
        for n in READS_48_KHZ {
            drain(&mut tx, &mut audio, &mut admitted).await?;
            let mut chunk = vec![1; n];
            assert_eq!(rustix::io::read(&rx, &mut chunk[..])?, n);
            assert!(chunk.iter().all(|&b| b == 0));
        }
        Ok(())
    }

    #[tokio::test]
    async fn stalled_graph_has_bounded_input_and_times_out() -> Result<()> {
        let (mut tx, mut rx) = tokio::net::unix::pipe::pipe()?;
        let mut admitted = Instant::now();
        let mut audio = Playout::new(admitted);
        for _ in 0..40 {
            audio.push(&[1; BLOCK], queued(&rx)?, Instant::now());
            drain(&mut tx, &mut audio, &mut admitted).await?;
        }
        let queued_before = queued(&rx)?;
        assert!((6 * BLOCK as u64..=7 * BLOCK as u64).contains(&queued_before));
        rx.read_exact(&mut [0; BLOCK]).await?;
        drain(&mut tx, &mut audio, &mut admitted).await?;
        assert!(queued(&rx)? >= queued_before - 8);
        admitted -= STALL;
        let stalled = drain(&mut tx, &mut audio, &mut admitted).await;
        assert!(stalled.unwrap_err().to_string().contains("stalled"));
        Ok(())
    }

    #[tokio::test]
    async fn decoder_exit_before_start_fails_immediately() -> Result<()> {
        let (_unworn_tx, unworn) = watch::channel(false);
        let (tx, mut pcm) = tokio::net::unix::pipe::pipe()?;
        drop(tx);
        let mut block = [0; BLOCK];
        let started = Arc::new(Notify::new());
        let result = timeout(
            Duration::from_millis(200),
            read_block(&mut pcm, &mut block, Some(started), &unworn),
        )
        .await
        .context("waited for START_TIMEOUT after decoder exit")?;
        let error = result
            .expect("misclassified decoder exit as NoAudio")
            .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);

        // Control: a live decoder still waits for START and reads PCM once started.
        let (mut tx, mut pcm) = tokio::net::unix::pipe::pipe()?;
        let started = Arc::new(Notify::new());
        let notify = started.clone();
        let producer = async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            notify.notify_one();
            tx.write_all(&[7; BLOCK]).await?;
            Ok::<_, std::io::Error>(())
        };
        let (read, _) = tokio::join!(
            read_block(&mut pcm, &mut block, Some(started), &unworn),
            producer
        );
        assert_eq!(read.unwrap()?, BLOCK);
        assert!(block.iter().all(|&b| b == 7));

        // Control: removing both AirPods before START still returns None.
        let (unworn_tx, unworn) = watch::channel(false);
        let (_tx, mut pcm) = tokio::net::unix::pipe::pipe()?;
        let started = Arc::new(Notify::new());
        let remove = async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            unworn_tx.send_replace(true);
        };
        let (read, ()) = tokio::join!(
            timeout(
                Duration::from_millis(200),
                read_block(&mut pcm, &mut block, Some(started), &unworn)
            ),
            remove
        );
        assert!(read?.is_none());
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
        let worker = tokio::spawn(run(packets, events, None, worn(None)));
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
    async fn consumer(rate: usize) -> Result<Child> {
        let mut command = Command::new("pw-cat");
        if rate == 48000 {
            // Only the private lab reader requests this graph configuration.
            command.env("PIPEWIRE_QUANTUM", "512/48000");
        }
        // With a policy manager, a manual pw-link can race its own routing.
        let managed = std::env::var_os("PLASMAPODS_POLICY_LAB").is_some();
        let target = if managed {
            "--target=PlasmaPods_HD"
        } else {
            "--target=0"
        };
        let reader = command
            .args(["-r", "--raw", &format!("--rate={rate}"), "--channels=1", "--format=s16", target, "-P"])
            .arg("{ node.name = MicReader adapter.auto-port-config = { mode = dsp monitor = false position = preserve } }")
            .arg("-")
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        if !managed {
            link_consumer().await?;
        }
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
                if input.send(Packet::new(packet.clone(), 0)).await.is_err() {
                    break;
                }
            }
        })
    }

    // The AirPods never report that neither one is worn.
    fn worn(demand: Option<watch::Sender<Demand>>) -> Capture {
        Capture::new(
            NAME.into(),
            demand,
            watch::channel(false).1,
            Mute::default(),
        )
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
        let worker = tokio::spawn(run(packets, events, None, worn(None)));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        let nodes = Command::new("pw-dump").output().await?;
        let nodes: Vec<serde_json::Value> = serde_json::from_slice(&nodes.stdout)?;
        let mut nodes = nodes.iter().map(|node| &node["info"]["props"]);
        let source = nodes.find(|props| props["node.name"] == "PlasmaPods_HD");
        assert_eq!(source.unwrap()["node.description"], LABEL);
        assert!(
            timeout(Duration::from_millis(100), rx.recv())
                .await
                .is_err()
        );
        let mut reader = consumer(64000).await?;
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
        let (demand, requested) = watch::channel(None);
        let worker = tokio::spawn(run(packets, events, None, worn(Some(demand))));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        // An app can leave before the AirPods send any audio, after the
        // source has started waiting for samples.
        let mut reader = consumer(64000).await?;
        assert_eq!(rx.recv().await, Some(Phase::Starting));
        assert!(requested.borrow().is_some());
        sleep(Duration::from_millis(300)).await;
        reader.kill().await?;
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        assert!(requested.borrow().is_none());
        // The second app leaves during a gap longer than the old PCM timeout.
        for frames in [400, 40] {
            let mut reader = consumer(64000).await?;
            assert_eq!(rx.recv().await, Some(Phase::Starting));
            requested.borrow().as_ref().unwrap().notify_one();
            let mut feed = stream(input.clone(), frames);
            assert_eq!(rx.recv().await, Some(Phase::Active));
            capture(&mut reader).await?;
            if frames == 40 {
                (&mut feed).await?;
                sleep(Duration::from_millis(1200)).await;
                assert!(requested.borrow().is_some());
            }
            reader.kill().await?;
            let idle = timeout(Duration::from_secs(1), rx.recv()).await?;
            assert_eq!(idle, Some(Phase::Ready));
            assert!(requested.borrow().is_none());
            feed.abort();
        }
        suspend(&bus).await?;
        timeout(Duration::from_secs(2), worker).await???;
        Ok(())
    }

    const PACKETS: u32 = 55;

    async fn send_tone(input: &mpsc::Sender<Packet>, jitter_ms: u64, mute: u64) -> Result<()> {
        let mut due = 0;
        let begin = tokio::time::Instant::now();
        for i in 0..PACKETS {
            let mut packet = framing::AUDIO.to_vec();
            packet.resize(22, 0);
            // Four copies of a steady 800 Hz unit (fdk-aac 2.0.3,
            // ELD, mono, SBR off, 24 kb/s, 480 samples). No device data.
            for j in 0..4 {
                packet.extend(((4 * i + j) * 180).to_le_bytes());
                packet.extend([
                    36, 133, 46, 214, 251, 127, 197, 127, 191, 227, 141, 85, 96, 44, 20, 60, 56,
                    207, 40, 231, 50, 243, 146, 92, 115, 25, 69, 169, 154, 102, 202, 135, 58, 86,
                    83, 12, 0,
                ]);
            }
            // Delay every tenth packet, then catch up without losing one.
            let delay = if i > 0 && i % 10 == 0 { jitter_ms } else { 0 };
            due = due.max(u64::from(i) * 30 + delay);
            tokio::time::sleep_until(begin + Duration::from_millis(due)).await;
            input
                .try_send(Packet::new(packet, mute))
                .map_err(|_| anyhow::anyhow!("packet queue full"))?;
        }
        Ok(())
    }

    fn check_tone(pcm: &[u8], rate: usize) -> Result<()> {
        // Each block carries six cycles. Clock correction changes the duration,
        // so count cycles as well as looking for silence between samples.
        let mut active = pcm
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .enumerate()
            .filter(|(_, sample)| sample.unsigned_abs() > 300);
        let (first, mut prev) = active.next().context("missing signal")?;
        let mut last = first;
        let mut gaps = 0;
        let mut cycles = u32::from(prev > 0);
        for (i, sample) in active {
            gaps += u32::from(i - last > rate * 3 / 1000); // 3 ms
            cycles += u32::from(prev < 0 && sample > 0);
            last = i;
            prev = sample;
        }
        let length = (last - first) * 1000 / rate;
        eprintln!(
            "cycles={cycles} gaps={gaps} voiced span={length} ms of {} ms",
            PACKETS * 30
        );
        assert_eq!(gaps, 0);
        // Allow for decoder warmup and the fade, less than one whole block.
        assert!(cycles + 5 >= PACKETS * 4 * 6);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires scripts/mic-lab's isolated PipeWire"]
    async fn continuous_audio() -> Result<()> {
        record_tone(64000).await
    }

    #[tokio::test]
    #[ignore = "requires scripts/mic-lab's isolated PipeWire"]
    async fn continuous_audio_at_48_khz_with_512_frames() -> Result<()> {
        record_tone(48000).await
    }

    async fn record_tone(rate: usize) -> Result<()> {
        let bus = lab().await?;
        let (input, packets) = mpsc::channel(8);
        let (events, mut rx) = mpsc::channel(4);
        let (demand, requested) = watch::channel(None);
        let worker = tokio::spawn(run(packets, events, None, worn(Some(demand))));
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        let mut reader = consumer(rate).await?;
        assert_eq!(rx.recv().await, Some(Phase::Starting));
        let mut out = reader.stdout.take().unwrap();
        let recording = tokio::spawn(async move {
            let mut pcm = Vec::new();
            out.read_to_end(&mut pcm).await.map(|_| pcm)
        });
        requested.borrow().as_ref().unwrap().notify_one();
        send_tone(&input, 42, 0).await?;
        assert_eq!(rx.recv().await, Some(Phase::Active));
        sleep(Duration::from_millis(250)).await;
        reader.kill().await?;
        let pcm = recording.await??;
        suspend(&bus).await?;
        timeout(Duration::from_secs(2), worker).await???;
        check_tone(&pcm, rate)
    }
}
