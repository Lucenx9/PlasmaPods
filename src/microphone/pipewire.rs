//! One virtual input per HD session and a silent player during capture.
//! Automatic input selection follows the pair's routing preference.
mod dictation;
mod losses;
mod native;
mod playout;
use super::{
    Demand, Microphone, Packet, Phase, Relaxed, Standby, Stats, framing,
    mute::{self, Mute},
};
use anyhow::{Context, Result, bail, ensure};
use losses::Losses;
use native::{Input, State, States, Stream};
use plasmapods::audio;
use playout::Playout;
use rusty_aac::decode::Decoder;
use std::{sync::Arc, time::Instant};
use tokio::{
    io::AsyncWriteExt,
    sync::{mpsc, watch},
    time::{Duration, timeout},
};
use zeroize::Zeroizing;

type Events = mpsc::Sender<Phase>;
type Packets = mpsc::Receiver<Packet>;

// Both the native pipe and the recording fixture expose their queued byte count.
trait PcmWriter: tokio::io::AsyncWrite + std::os::fd::AsFd + Unpin {}
impl<T: tokio::io::AsyncWrite + std::os::fd::AsFd + Unpin> PcmWriter for T {}

// The stable node name lets WirePlumber find the input again if the user made it
// the default. The label starts with the pair's name, which can be any text. SPA-JSON
// reads a quoted JSON string, but some versions reject control characters in it.
fn properties(pair: &str, instance: Option<&str>, dictation: Option<&str>) -> String {
    let pair: String = pair.chars().filter(|c| !c.is_control()).take(64).collect();
    let label = serde_json::Value::from(format!("{} (PlasmaPods HD)", pair.trim()).trim_start());
    let mut node = match (dictation, instance) {
        (None, None) => "PlasmaPods_HD".to_owned(),
        (None, Some(_)) => audio::HD_AUTO.to_owned(),
        (Some(_), None) => "pods_input.plasmapods".to_owned(),
        (Some(_), Some(_)) => audio::DICTATION_AUTO.to_owned(),
    };
    if let Some(id) = instance {
        node.push_str(&format!(r#" plasmapods.instance = "{id}""#));
    }
    if let Some(id) = dictation {
        node.push_str(&format!(r#" plasmapods.dictation = "{id}""#));
    }
    // A 20 ms hint rounds down to 512 frames on common 44.1/48 kHz graphs.
    // Leave room for 1024 unless a reader needs a shorter cycle.
    // The link group lets the last reader pause an otherwise unlinked
    // source even when it shares a running driver on PipeWire 1.6.
    format!(
        "{{ media.class = Audio/Source node.virtual = false node.name = {node}
          node.autoconnect = false node.slow-resume = true node.rate = 1/64000 node.latency = 1024/44100
          node.description = {label} node.link-group = PlasmaPods_HD priority.session = 1
          adapter.auto-port-config = {{ mode = dsp monitor = false position = preserve }} }}"
    )
}

/// Playback failure is independent of capture. Dropping this task removes
/// the player even while waiting for WirePlumber to link it to the output.
pub(super) async fn keep_stereo_awake(pair: bluer::Address) -> Result<()> {
    let props = audio::silence_properties(pair).await?;
    let (_player, mut states) = Stream::open(props, None, Mute::default()).await?;
    loop {
        timeout(
            Duration::from_secs(3),
            wait_for_transition(&mut states, State::Streaming),
        )
        .await
        .context("Silent playback did not start")??;
        wait_for_transition(&mut states, State::Paused).await?;
    }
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
    packets: Packets,
    events: Events,
    ready: Phase,
    mut capture: Capture,
) -> Result<Phase> {
    let io = Input::pipe()?;
    capture.input = Some(io.1.clone());
    let mute = capture.mute.clone();
    mute.hold();
    let (source, states) =
        Stream::open(capture.properties(), capture.input.clone(), mute.clone()).await?;
    let card = capture.card.take();
    let calls = record_calls(io, states, (events, ready), (packets, capture));
    let calls = async {
        match card {
            Some(card) => with_card(card, |id| source.set_card(id), calls).await,
            None => calls.await,
        }
    };
    tokio::select! {
        result = calls => result,
        never = mute.follow(|muted| source.set_mute(muted)) => match never {},
    }
}

async fn with_card(
    mut card: watch::Receiver<Option<u32>>,
    mut update: impl FnMut(Option<u32>) -> Result<()>,
    calls: impl Future<Output = Result<Phase>>,
) -> Result<Phase> {
    tokio::pin!(calls);
    loop {
        tokio::select! {
            result = &mut calls => return result,
            changed = card.changed() => {
                if changed.is_err() { return calls.await; }
                let id = *card.borrow_and_update();
                if let Err(error) = update(id) {
                    // A later card change can restore discovery. A failed
                    // stream still reports its own state transition.
                    eprintln!("HD microphone: could not refresh card metadata: {error}");
                }
            }
        }
    }
}

async fn record_calls(
    (mut output, input): (tokio::net::unix::pipe::Sender, Arc<Input>),
    mut states: States,
    (events, ready): (Events, Phase),
    (mut packets, mut capture): (Packets, Capture),
) -> Result<Phase> {
    let routing = capture.automatic_route();
    let _routing = wait_for_consumer(&mut states, &events, ready, routing)
        .await
        .context("PipeWire source unavailable")?;
    input.opened();
    capture.opened();
    let mut retrying = false;
    loop {
        capture.active = false;
        retrying = tokio::select! {
            biased;
            result = wait_for_transition(&mut states, State::Paused) => {
                result?;
                capture.mute.closed();
                capture.retries = RETRIES;
                false
            }
            result = async {
                if !capture.prepare(&mut output, (&events,ready), retrying).await? {
                    return Ok(Phase::NoAudio);
                }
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
        discard_available(&input.reader).context("Could not clear idle microphone")?;
        if retrying {
            // Always stop on timeout, even if an earlier call succeeded.
            capture.reused = false;
            events.send(ready).await?;
            continue;
        }
        capture.reused = capture
            .try_reuse(&events, &mut states, &mut packets)
            .await?;
        if !capture.reused {
            events.send(ready).await?;
            wait_for_transition(&mut states, State::Streaming).await?;
        }
        input.opened();
        capture.opened();
    }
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

async fn wait_for_transition(states: &mut States, expected: State) -> Result<()> {
    ensure!(
        states.recv().await == Some(expected),
        "Unexpected PipeWire stream transition"
    );
    Ok(())
}

async fn wait_for_consumer(
    states: &mut States,
    events: &Events,
    phase: Phase,
    instance: Option<(String, &'static str)>,
) -> Result<tokio::task::JoinSet<()>> {
    events.send(phase).await?;
    // Keep serving readers during selection. Dropping this source cancels
    // any lookup or request still pending for this instance.
    let mut routing = tokio::task::JoinSet::new();
    if let Some((id, name)) = instance {
        let notify = events.clone();
        routing.spawn(select_input(id, name, notify));
    }
    wait_for_transition(states, State::Streaming).await?;
    Ok(routing)
}

async fn select_input(id: String, name: &str, events: Events) {
    if audio::prefer_hd_input(&id, name).await.is_ok()
        || events.send(Phase::DefaultFailed).await.is_err()
    {
        return;
    }
    // Allow a manual correction to clear the warning without reopening HD.
    // Never repeat the write, even if the request itself timed out.
    let mut delay = Duration::from_secs(1);
    loop {
        tokio::time::sleep(delay).await;
        if audio::hd_input_selected(name).await {
            let _ = events.send(Phase::DefaultRestored).await;
            return;
        }
        delay = (delay * 2).min(Duration::from_secs(30));
    }
}

pub struct Capture {
    pair: String,
    link: Option<crate::bluetooth::Link>,
    instance: Option<String>,
    dictation: Option<(bluer::Address, String)>,
    preparing: Option<super::doap::Preparation>,
    dictation_retry_at: tokio::time::Instant,
    card: Option<watch::Receiver<Option<u32>>>,
    reader: (Instant, u64),
    demand: Option<watch::Sender<Demand>>,
    unworn: watch::Receiver<bool>,
    mute: Mute,
    stats: Arc<Stats>,
    retries: u8,
    active: bool,
    reused: bool,
    standby: watch::Receiver<Standby>,
    input: Option<Arc<Input>>,
}

impl Capture {
    /// Without a demand channel the source serves a single call.
    pub fn new(
        pair: String,
        demand: Option<watch::Sender<Demand>>,
        microphone: &Microphone,
    ) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Single-call requests from older widgets never grant routing permission.
        let next_id = || {
            format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )
        };
        // A trial never inherits routing, standby or dictation from saved settings.
        let trial = microphone.trial.as_ref();
        let instance =
            (demand.is_some() && trial.is_none() && microphone.default_input).then(next_id);
        let allow_dictation = trial.map_or(microphone.dictation, |t| t.dictation);
        let dictation = microphone
            .shutdown_link
            .as_ref()
            .filter(|_| demand.is_some() && allow_dictation)
            .map(|link| (link.device.address(), next_id()));
        Self {
            pair,
            link: microphone.link(),
            instance,
            card: dictation.as_ref().map(|_| microphone.card.subscribe()),
            preparing: dictation
                .as_ref()
                .map(|(pair, _)| super::doap::Preparation::new(*pair)),
            dictation_retry_at: tokio::time::Instant::now(),
            dictation,
            reader: (Instant::now(), microphone.mute.changes()),
            demand,
            unworn: microphone.unworn.subscribe(),
            mute: microphone.mute.clone(),
            stats: microphone.stats.clone(),
            retries: RETRIES,
            active: false,
            reused: false,
            standby: if trial.is_some() {
                watch::channel(Standby::default()).1
            } else {
                microphone.standby.subscribe()
            },
            input: None,
        }
    }

    fn automatic_route(&mut self) -> Option<(String, &'static str)> {
        let name = if self.dictation.is_some() {
            audio::DICTATION_AUTO
        } else {
            audio::HD_AUTO
        };
        self.instance.take().map(|id| (id, name))
    }

    fn properties(&self) -> String {
        let id = self.dictation.as_ref().map(|(_, id)| id.as_str());
        let mut props = properties(&self.pair, self.instance.as_deref(), id);
        if let Some(card) = self.card.as_ref().and_then(|rx| *rx.borrow()) {
            props.insert_str(props.len() - 1, &format!("pods.device.id = {card} "));
        }
        props
    }

    fn opened(&mut self) {
        self.stats.played.store(false, Relaxed);
        self.mute.opened();
        self.reader = (Instant::now(), self.mute.changes());
    }

    fn can_hold(&self) -> bool {
        self.active && self.standby.borrow().enabled && !self.removed()
    }

    async fn prepare(
        &mut self,
        output: &mut impl PcmWriter,
        idle: (&Events, Phase),
        retrying: bool,
    ) -> Result<bool> {
        let (events, ready) = idle;
        feed_silence(output, async {
            if retrying {
                // A busy session sends STOP only once it receives the last phase.
                let _ = events.reserve().await;
                tokio::time::sleep(super::STOP_SETTLE).await;
            }
            // The AirPods send no audio while neither one is worn.
            let _ = self.unworn.wait_for(|unworn| !unworn).await;
        })
        .await?;
        if !retrying && self.dictation.is_some() {
            dictation::try_record(output, events, self, ready).await?;
            return Ok(!self.removed());
        }
        Ok(true)
    }

    async fn try_reuse(
        &mut self,
        events: &Events,
        states: &mut States,
        packets: &mut Packets,
    ) -> Result<bool> {
        if !self.can_hold() {
            return Ok(false);
        }
        events.send(Phase::Standby).await?;
        self.wait_for_reader(states, packets).await
    }

    async fn wait_for_reader(
        &mut self,
        states: &mut States,
        packets: &mut Packets,
    ) -> Result<bool> {
        // Drop queued packets even if the session has not yet read Standby.
        let discard = async { while packets.recv().await.is_some() {} };
        tokio::select! {
            biased;
            _ = self.unworn.changed() => Ok(false),
            () = standby_expired(&mut self.standby) => Ok(false),
            () = discard => bail!("Microphone closed"),
            result = wait_for_transition(states, State::Streaming) => result.map(|()| true),
        }
    }

    fn timeout(&self, first: bool) {
        if !self.removed() {
            self.stats.timeout(first);
        }
    }

    // `serve` waits for an AirPod to be worn, so any change since then explains the
    // silence, even if one is back in. A source for a single call cannot wait again.
    fn removed(&self) -> bool {
        self.demand.is_some() && self.unworn.has_changed().unwrap_or(false)
    }

    // Both setup and radio timeouts spend one try, unless the AirPods came out.
    fn take_retry(&mut self) -> bool {
        if self.removed() {
            return true;
        }
        if self.retries == 0 || self.demand.is_none() {
            return false;
        }
        self.retries -= 1;
        true
    }
}

// Dropping the silent stereo player on Standby lets the sink report real playback.
async fn standby_expired(state: &mut watch::Receiver<Standby>) {
    let minute = tokio::time::sleep(Duration::from_secs(60));
    tokio::select! {
        _ = state.wait_for(|s| !s.enabled) => return,
        () = minute => {}
    }
    let _ = state.wait_for(|s| !s.enabled || !s.playing).await;
}

// Keep checking that PipeWire consumes the input during setup.
async fn feed_silence<F: Future>(output: &mut impl PcmWriter, until: F) -> Result<F::Output> {
    let mut playout = Playout::new(Instant::now());
    let mut admitted = Instant::now();
    // The native callback fills short reads with silence. During setup we
    // only need to probe for a stalled reader. Readiness wakes us directly.
    let mut tick = tokio::time::interval(STALL / 4);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    tokio::pin!(until);
    loop {
        tokio::select! {
            biased;
            result = &mut until => return Ok(result),
            _ = tick.tick() => drain(output, &mut playout, &mut admitted).await?,
        }
    }
}

async fn transfer(
    output: &mut impl PcmWriter,
    packets: &mut Packets,
    events: &Events,
    capture: &mut Capture,
) -> Result<Phase> {
    let mut voice = Voice::new()?;
    let mut playout = Playout::new(Instant::now()).with_capture(capture);
    let mut admitted = Instant::now();
    let mut tick = tokio::time::interval(CADENCE);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let first = voice.losses.units == 0;
        let packet = {
            let next = voice.receive(packets, events, capture);
            tokio::pin!(next);
            loop {
                tokio::select! {
                    biased;
                    result = &mut next => break result?,
                    _ = tick.tick() => {
                        playout.set_mute(capture.mute.changes());
                        drain(output, &mut playout, &mut admitted).await?;
                    }
                }
            }
        };
        let Some(packet) = packet else {
            if voice.damage_deadline.is_some() {
                eprintln!("HD microphone: no valid AAC after decoder damage");
                capture.stats.aac_errors.fetch_add(1, Relaxed);
            } else {
                capture.timeout(first);
                voice.report_timeout(capture.removed());
            }
            return Ok(Phase::NoAudio);
        };
        let waiting = queued(output)?;
        playout.set_mute(capture.mute.changes());
        voice.forward(&packet, &capture.stats, |pcm, tag| {
            playout.push_decoded((pcm, tag), waiting, Instant::now());
        })?;
        playout.set_mute(capture.mute.changes());
        drain(output, &mut playout, &mut admitted).await?;
        if first && voice.losses.units != 0 {
            playout.schedule_standby(&mut tick);
            capture.retries = RETRIES;
            events.send(Phase::Active).await?;
            capture.active = true;
        }
    }
}

// The first packet waits for START. Keep the setup deadline separate from
// the radio deadline on reusable inputs. A removal cancels a queued request.
async fn next_packet(
    packets: &mut Packets,
    events: &Events,
    capture: &Capture,
    first: bool,
) -> Result<Option<Packet>> {
    let deadline = tokio::time::Instant::now() + PCM_TIMEOUT;
    let reusable = capture.demand.is_some();
    let limit = if reusable { START_TIMEOUT } else { PCM_TIMEOUT };
    if first
        && !timeout(limit, start(packets, events, capture))
            .await
            .unwrap_or(Ok(false))?
    {
        if let Some(demand) = &capture.demand {
            demand.send_replace(None);
        }
        return Ok(None);
    }
    match (reusable, first) {
        (false, _) => receive_until(packets, deadline).await,
        (true, true) => receive_until(packets, tokio::time::Instant::now() + FIRST_AUDIO).await,
        (true, false) => {
            running_packet(packets, capture, tokio::time::Instant::now() + UPLINK_STALL).await
        }
    }
}

// A media action can occupy the session for two seconds while packets
// accumulate in the socket. Allow the original deadline for that backlog.
async fn running_packet(
    packets: &mut Packets,
    capture: &Capture,
    stall_at: tokio::time::Instant,
) -> Result<Option<Packet>> {
    // timeout_at still accepts queued packets after the stall, up to this hard limit.
    let deadline = stall_at + (PCM_TIMEOUT - UPLINK_STALL);
    if tokio::time::Instant::now() >= deadline {
        return Ok(None);
    }
    let packet = receive_until(packets, stall_at).await?;
    if packet.is_some() || capture.link.as_ref().is_none_or(|link| link.drained()) {
        return Ok(packet);
    }
    receive_until(packets, deadline).await
}

async fn receive_until(
    packets: &mut Packets,
    deadline: tokio::time::Instant,
) -> Result<Option<Packet>> {
    match tokio::time::timeout_at(deadline, packets.recv()).await {
        Ok(packet) => packet.context("Microphone closed").map(Some),
        Err(_) => Ok(None),
    }
}

async fn start(packets: &mut Packets, events: &Events, capture: &Capture) -> Result<bool> {
    let slot = events.reserve().await?;
    // Only packets received for this START may reach the next reader.
    while packets.try_recv().is_ok() {}
    let Some(demand) = &capture.demand else {
        slot.send(Phase::Starting);
        return Ok(true);
    };
    request_stream(slot, demand, capture, None).await
}

pub(super) async fn request_stream(
    slot: mpsc::Permit<'_, Phase>,
    demand: &watch::Sender<Demand>,
    capture: &Capture,
    dictation: Option<Arc<super::doap::Service>>,
) -> Result<bool> {
    let started = Arc::new(super::Start {
        dictation,
        ..Default::default()
    });
    demand.send_replace(Some(started.clone()));
    slot.send(Phase::Starting);
    let mut unworn = capture.unworn.clone();
    tokio::select! {
        biased;
        () = started.accepted.notified() => Ok(true),
        () = started.refused.notified() => Ok(false),
        Ok(()) = unworn.changed() => Ok(false),
    }
}

const BLOCK: usize = 960; // 480 mono samples at 64 kHz
const CADENCE: Duration = Duration::from_micros(7500);
// A reusable input gets three attempts, including a stalled stream.
const RETRIES: u8 = 2;
// The session can spend two seconds waiting for the player before reading audio.
const FIRST_AUDIO: Duration = Duration::from_millis(2500);
const UPLINK_STALL: Duration = Duration::from_secs(1);
// Legacy single calls and dictation keep their original timeout.
const PCM_TIMEOUT: Duration = Duration::from_secs(3);
// Allow for both two-second pactl calls and START.
const START_TIMEOUT: Duration = Duration::from_secs(6);
const STALL: Duration = Duration::from_secs(1);

// Bytes queued for the next graph cycle.
fn queued(output: &impl std::os::fd::AsFd) -> Result<u64> {
    rustix::io::ioctl_fionread(output).context("Audio pipe unavailable")
}

async fn drain(
    output: &mut impl PcmWriter,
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

fn decoder_for_voice() -> Result<Decoder> {
    // Same AudioSpecificConfig as the offline FLV experiment. These are
    // raw units, so never guess the format from the first two bytes.
    let config = rusty_aac::config::parse(&framing::AAC_ELD)?;
    Decoder::with_stream_config(config).context("AAC-ELD unavailable")
}

fn pcm(frame: rusty_aac::DecodedAudio) -> Result<Zeroizing<[u8; BLOCK]>> {
    let samples = Zeroizing::new(frame.samples);
    ensure!(
        frame.channels == 1 && frame.sample_rate == 48000 && samples.len() == BLOCK / 2,
        "Unexpected AAC format"
    );
    let mut pcm = Zeroizing::new([0; BLOCK]);
    for (out, sample) in pcm.as_chunks_mut::<2>().0.iter_mut().zip(samples.iter()) {
        ensure!(sample.is_finite(), "Invalid AAC sample");
        *out = ((sample * 32768.0).round() as i16).to_le_bytes();
    }
    Ok(pcm)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Block {
    Decoded,
    Repeat,
    Damaged,
}

#[derive(Clone, Copy)]
struct Tag {
    kind: Block,
    mute: u64,
}

struct Voice {
    decoder: Decoder,
    losses: Losses,
    mute: u64,
    damage_deadline: Option<tokio::time::Instant>,
}

impl Voice {
    fn new() -> Result<Self> {
        Ok(Self {
            decoder: decoder_for_voice()?,
            losses: Losses::default(),
            mute: 0,
            damage_deadline: None,
        })
    }

    async fn receive(
        &self,
        packets: &mut Packets,
        events: &Events,
        capture: &Capture,
    ) -> Result<Option<Packet>> {
        // More damaged packets must neither repeat START nor extend the stall deadline.
        if let Some(deadline) = self.damage_deadline {
            return running_packet(packets, capture, deadline).await;
        }
        next_packet(packets, events, capture, self.losses.units == 0).await
    }

    fn forward(
        &mut self,
        packet: &Packet,
        stats: &Stats,
        mut send: impl FnMut(&[u8; BLOCK], Tag),
    ) -> Result<()> {
        // Startup silence must not count as the first PCM delivered to the reader.
        let mut decoded = self.losses.units != 0;
        self.visit(packet, |pcm, tag| {
            let count = match tag.kind {
                Block::Decoded => &stats.aac_units,
                Block::Repeat => &stats.aac_repeats,
                Block::Damaged => &stats.aac_damaged,
            };
            count.fetch_add(1, Relaxed);
            decoded |= tag.kind == Block::Decoded;
            if decoded {
                send(pcm, tag);
            }
        })
        .inspect_err(|_| {
            stats.aac_errors.fetch_add(1, Relaxed);
        })
    }

    fn report_timeout(&self, removed: bool) {
        if !removed {
            let sent = self.losses.units + self.losses.repeats;
            let pcm = if sent == 0 { "no" } else { "yes" };
            eprintln!("HD microphone: PCM timeout (AAC units sent={sent}, first PCM={pcm})");
        }
    }

    fn reset_decoder(&mut self) -> Result<()> {
        self.decoder = decoder_for_voice()?;
        self.losses.forget();
        Ok(())
    }

    fn decode(&mut self, unit: &[u8], repeat: bool) -> Result<(Zeroizing<[u8; BLOCK]>, Block)> {
        let frame = match self.decoder.decode(unit, None) {
            Ok(frame) => frame,
            Err(rusty_aac::Error::InvalidData(_)) if !repeat => {
                // Keep one block of timing. The damaged unit may already be
                // saved as the replacement for the next gap.
                self.reset_decoder()?;
                self.damage_deadline
                    .get_or_insert_with(|| tokio::time::Instant::now() + UPLINK_STALL);
                return Ok((Zeroizing::new([0; BLOCK]), Block::Damaged));
            }
            Err(error) => return Err(error).context("Malformed audio"),
        };
        let pcm = pcm(frame)?;
        if repeat {
            self.losses.repeats += 1;
            return Ok((pcm, Block::Repeat));
        }
        self.losses.units += 1;
        self.damage_deadline = None;
        Ok((pcm, Block::Decoded))
    }

    fn visit(&mut self, packet: &Packet, mut send: impl FnMut(&[u8; BLOCK], Tag)) -> Result<()> {
        let mute = packet.mute;
        if mute != self.mute {
            // AAC-ELD combines three previous blocks with the current one.
            // Neither that history nor a loss replacement may cross a mute.
            self.reset_decoder()?;
            self.mute = mute;
        }
        let units = framing::units(&packet.audio).context("Malformed audio")?;
        let (last, times) = self.losses.before(&units);
        let repeats = std::iter::repeat_n((last.as_slice(), true), times);
        let received = units.into_iter().map(|(_, unit)| (unit, false));
        for (unit, repeat) in repeats.chain(received) {
            let (pcm, kind) = self.decode(unit, repeat)?;
            send(&pcm, Tag { kind, mute });
        }
        Ok(())
    }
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
    use std::process::Stdio;
    use tokio::{
        io::AsyncReadExt,
        process::{Child, Command},
        time::sleep,
    };

    mod microphone_decode;
    mod microphone_default;
    mod microphone_gap;

    const NAME: &str = r#"Ada's "Pods" { a = \ }"#;
    // The label drops control characters, which PipeWire can reject, and extra length.
    const LABEL: &str = r#"Ada's "Pods" { a = \ } (PlasmaPods HD)"#;

    #[test]
    fn the_input_is_labelled_with_the_quoted_pair_name() {
        let properties = properties(&format!("{NAME}\u{7f}\n\0"), None, None);
        let label = properties.split_once("node.description = ").unwrap().1;
        let mut values = serde_json::Deserializer::from_str(label).into_iter::<String>();
        assert_eq!(values.next().unwrap().unwrap(), LABEL);
        // BlueZ accepts a name made only of spaces.
        for (name, label) in [
            (" \n", "(PlasmaPods HD)"),
            (" Buds ", "Buds (PlasmaPods HD)"),
        ] {
            let properties = super::properties(name, None, None);
            assert!(
                properties.contains(&format!("description = \"{label}\"")),
                "{properties}"
            );
        }
        assert!(super::properties(&"é".repeat(200_000), None, None).len() < 1000);
        assert!(properties.contains("node.name = PlasmaPods_HD\n"));
    }

    // pipewire-pulse reports other inputs as virtual, which Plasma's volume applet hides.
    #[test]
    fn plasmas_volume_applet_lists_every_input() {
        for instance in [None, Some("1")] {
            for dictation in [None, Some("1")] {
                let properties = properties(NAME, instance, dictation);
                assert!(properties.contains("node.virtual = false"), "{properties}");
            }
        }
    }

    #[tokio::test]
    async fn pipewire_faults_are_not_normal_client_exits() {
        let (tx, mut states) = mpsc::channel(2);
        tx.try_send(State::Failed).unwrap();
        tx.try_send(State::Streaming).unwrap();
        let (events, mut rx) = mpsc::channel(4);
        assert!(
            wait_for_consumer(&mut states, &events, Phase::Ready, None)
                .await
                .is_err()
        );
        assert_eq!(rx.recv().await, Some(Phase::Ready));
        drop(tx);
        assert!(
            wait_for_transition(&mut states, State::Streaming)
                .await
                .is_ok()
        );
        assert!(
            wait_for_transition(&mut states, State::Paused)
                .await
                .is_err()
        );
    }

    // Bytes requested by pw-cat 1.4.2 for four 512-frame reads at 48 kHz
    // from the 64 kHz mono s16 pipe, including resampler startup.
    const READS_48_KHZ: [usize; 4] = [1444, 1366, 1366, 1364];

    #[tokio::test(start_paused = true)]
    async fn a_setup_timeout_cancels_the_unsent_start_but_can_retry() -> Result<()> {
        let (_input, mut packets) = mpsc::channel(1);
        let (events, mut phases) = mpsc::channel(1);
        let (demand, request) = watch::channel(None);
        let mut capture = worn(Some(demand));
        let packet = next_packet(&mut packets, &events, &capture, true).await?;
        assert!(packet.is_none());
        assert_eq!(phases.try_recv()?, Phase::Starting);
        assert!(request.borrow().is_none());
        assert!(capture.take_retry());
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn only_running_reusable_streams_time_out_after_one_second() -> Result<()> {
        let (_input, mut packets) = mpsc::channel(1);
        let (events, mut phases) = mpsc::channel(1);
        for (reusable, first, ms) in [
            (true, true, 2500),
            (false, true, 3000),
            (false, false, 3000),
            (true, false, 1000),
        ] {
            let (demand, request) = watch::channel(None);
            let capture = worn(reusable.then_some(demand));
            let before = tokio::time::Instant::now();
            let radio = async {
                if first {
                    assert_eq!(phases.recv().await, Some(Phase::Starting));
                    if reusable {
                        // Waiting on the previous playback restart is separate.
                        sleep(Duration::from_secs(4)).await;
                        request.borrow().as_ref().unwrap().notify_one();
                    }
                }
            };
            let next = next_packet(&mut packets, &events, &capture, first);
            let (packet, ()) = tokio::join!(next, radio);
            assert!(packet?.is_none());
            let setup = if reusable && first { 4000 } else { 0 };
            assert_eq!(before.elapsed(), Duration::from_millis(ms + setup));
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_sent_start_wins_over_a_brief_removal() -> Result<()> {
        let (_input, mut packets) = mpsc::channel(1);
        let (events, mut phases) = mpsc::channel(1);
        let (demand, request) = watch::channel(None);
        let mut capture = worn(Some(demand));
        let (unworn, status) = watch::channel(false);
        capture.unworn = status;
        for _ in 0..64 {
            capture.unworn.borrow_and_update();
            let setup = start(&mut packets, &events, &capture);
            tokio::pin!(setup);
            assert!(futures_util::poll!(&mut setup).is_pending());
            assert_eq!(phases.try_recv()?, Phase::Starting);
            request.borrow().as_ref().unwrap().notify_one();
            unworn.send_replace(true);
            unworn.send_replace(false);
            assert!(setup.await?, "START was already sent");
        }
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn a_legacy_call_has_three_seconds_including_setup() -> Result<()> {
        let (_input, mut packets) = mpsc::channel(1);
        let (events, mut phases) = mpsc::channel(1);
        let capture = worn(None);
        events.send(Phase::Ready).await?;
        let before = tokio::time::Instant::now();
        let busy = async {
            sleep(Duration::from_secs(2)).await;
            assert_eq!(phases.recv().await, Some(Phase::Ready));
            assert_eq!(phases.recv().await, Some(Phase::Starting));
        };
        let next = next_packet(&mut packets, &events, &capture, true);
        let (packet, ()) = tokio::join!(next, busy);
        assert!(packet?.is_none());
        assert_eq!(before.elapsed(), Duration::from_secs(3));
        Ok(())
    }

    #[tokio::test]
    async fn queued_packets_are_dropped_before_start() -> Result<()> {
        let (events, mut phases) = mpsc::channel(1);
        let (demand, requested) = watch::channel(None);
        let capture = worn(Some(demand));
        let (sender, mut packets) = mpsc::channel(2);
        sender.send(Packet::new(vec![1], 0)).await?;
        let radio = async {
            assert_eq!(phases.recv().await, Some(Phase::Starting));
            requested.borrow().as_ref().unwrap().notify_one();
            sender.send(Packet::new(vec![2], 0)).await.unwrap();
        };
        let next = next_packet(&mut packets, &events, &capture, true);
        let (packet, ()) = tokio::join!(next, radio);
        assert_eq!(&packet?.unwrap().audio[..], &[2]);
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

    #[tokio::test(start_paused = true)]
    async fn waiting_for_a_bud_checks_the_reader_without_running_the_voice_clock() -> Result<()> {
        let (mut output, input) = Input::pipe()?;
        let mut writes = 0;
        let started = tokio::time::Instant::now();
        feed_silence(&mut output, async {
            // Consume every 10 ms until the wearer returns between two probes.
            for _ in 0..103 {
                sleep(Duration::from_millis(10)).await;
                if queued(&input.reader)? > 0 {
                    discard_available(&input.reader)?;
                    writes += 1;
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .await??;
        assert!((4..=5).contains(&writes), "{writes} refills while waiting");
        assert!(started.elapsed() < Duration::from_millis(1200));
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

    async fn link_consumer(source: &str) -> Result<()> {
        timeout(Duration::from_secs(2), async {
            loop {
                let status = Command::new("pw-link")
                    .args([&format!("{source}:capture_MONO"), "MicReader:input_MONO"])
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
    pub(super) async fn consumer(rate: usize) -> Result<Child> {
        read_source(rate, "PlasmaPods_HD").await
    }

    async fn read_source(rate: usize, source: &str) -> Result<Child> {
        let mut command = Command::new("pw-record");
        if rate == 48000 {
            // Only the private lab reader requests this graph configuration.
            command.env("PIPEWIRE_QUANTUM", "512/48000");
        } else if rate == 16000 {
            // Match the reader in Pods' warm reopen test.
            command.args(["--latency=20ms", "--quality=10"]);
        }
        // With a policy manager, a manual pw-link can race its own routing.
        let managed = std::env::var_os("PLASMAPODS_POLICY_LAB").is_some();
        let target = if managed {
            "--target=PlasmaPods_HD"
        } else {
            "--target=0"
        };
        let reader = command
            .args(["--raw", &format!("--rate={rate}"), "--channels=1", "--format=s16", target, "-P"])
            .arg("{ node.name = MicReader adapter.auto-port-config = { mode = dsp monitor = false position = preserve } }")
            .arg("-")
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        if !managed {
            link_consumer(source).await?;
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
    pub(super) fn stream(input: mpsc::Sender<Packet>, frames: u32) -> tokio::task::JoinHandle<()> {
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
        Capture::new(NAME.into(), demand, &Microphone::default())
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
        let source = nodes
            .find(|props| props["node.name"] == "PlasmaPods_HD")
            .unwrap();
        assert_eq!(source["node.description"], LABEL);
        let latency = source["node.latency"].as_str().unwrap();
        let (frames, rate) = latency.split_once('/').unwrap();
        assert!(
            frames.parse::<u64>()? * 44100 >= 1024 * rate.parse::<u64>()?,
            "{latency} requests less than 1024 frames at 44.1 kHz"
        );
        assert_eq!(source["node.slow-resume"], true);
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

    #[tokio::test]
    #[ignore = "requires scripts/mic-lab's isolated PipeWire"]
    async fn a_fast_reopen_cannot_read_until_the_worker_discards_old_audio() -> Result<()> {
        let _bus = lab().await?;
        let (mut output, input) = Input::pipe()?;
        let (_source, mut states) = Stream::open(
            properties(NAME, None, None),
            Some(input.clone()),
            Mute::default(),
        )
        .await?;
        let mut first = consumer(64000).await?;
        wait_for_transition(&mut states, State::Streaming).await?;
        input.opened();
        capture(&mut first).await?;
        first.kill().await?;
        wait_for_transition(&mut states, State::Paused).await?;
        // Simulate an in-flight write by the previous recording, before the
        // worker has processed the pause. The new reader is already linked.
        output.write_all(&[32; BLOCK]).await?;
        let mut next = consumer(64000).await?;
        wait_for_transition(&mut states, State::Streaming).await?;
        let mut pcm = [1; 8192];
        let out = next.stdout.as_mut().unwrap();
        timeout(Duration::from_secs(2), out.read_exact(&mut pcm)).await??;
        assert!(pcm.iter().all(|&b| b == 0));
        assert_eq!(queued(&output)?, BLOCK as u64);
        discard_available(&input.reader)?;
        input.opened();
        output.write_all(&[16; BLOCK]).await?;
        timeout(Duration::from_secs(2), async {
            while pcm.iter().all(|&b| b == 0) {
                out.read_exact(&mut pcm).await?;
            }
            std::io::Result::Ok(())
        })
        .await??;
        next.kill().await?;
        Ok(())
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
        // The second app leaves while STOP settles after a running stream stalls.
        for frames in [400, 40] {
            let mut reader = consumer(64000).await?;
            assert_eq!(rx.recv().await, Some(Phase::Starting));
            requested.borrow().as_ref().unwrap().notify_one();
            let mut feed = stream(input.clone(), frames);
            assert_eq!(rx.recv().await, Some(Phase::Active));
            capture(&mut reader).await?;
            if frames == 40 {
                (&mut feed).await?;
                let idle = timeout(Duration::from_millis(1800), rx.recv()).await?;
                assert_eq!(idle, Some(Phase::Ready));
                assert!(requested.borrow().is_none());
            }
            reader.kill().await?;
            let idle = timeout(Duration::from_secs(1), rx.recv()).await?;
            assert_eq!(idle, Some(Phase::Ready));
            assert!(requested.borrow().is_none());
            feed.abort();
        }
        assert!(
            timeout(Duration::from_millis(1200), rx.recv())
                .await
                .is_err()
        );
        suspend(&bus).await?;
        timeout(Duration::from_secs(2), worker).await???;
        Ok(())
    }

    // A steady 800 Hz unit (fdk-aac 2.0.3,
    // ELD, mono, SBR off, 24 kb/s, 480 samples). No device data.
    const TONE: &[u8] = &[
        36, 133, 46, 214, 251, 127, 197, 127, 191, 227, 141, 85, 96, 44, 20, 60, 56, 207, 40, 231,
        50, 243, 146, 92, 115, 25, 69, 169, 154, 102, 202, 135, 58, 86, 83, 12, 0,
    ];

    const PACKETS: u32 = 55;

    async fn send_tone(input: &mpsc::Sender<Packet>, jitter_ms: u64, mute: u64) -> Result<()> {
        let mut due = 0;
        let begin = tokio::time::Instant::now();
        for i in 0..PACKETS {
            let mut packet = framing::AUDIO.to_vec();
            packet.resize(22, 0);
            for j in 0..4 {
                packet.extend(((4 * i + j) * 180).to_le_bytes());
                packet.extend(TONE);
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
        // Allow two extra graph cycles for the final samples at 4096/48000.
        sleep(Duration::from_millis(450)).await;
        reader.kill().await?;
        let pcm = recording.await??;
        suspend(&bus).await?;
        timeout(Duration::from_secs(2), worker).await???;
        check_tone(&pcm, rate)
    }
}
