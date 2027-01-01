//! Experimental 0x58 uplink. The selected ear (command 0x01) is independent
//! of the transport. HD activation, routing and standby are per-pair choices.
mod autoswitch;
mod doap;
mod framing;
mod mute;
mod pipewire;
mod stats;
mod trial;
use crate::bluetooth::Link;
use anyhow::{Result, ensure};
pub use mute::Mute;
use plasmapods::audio;
use serde::Serialize;
use stats::Stats;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use tokio::{
    sync::{Notify, mpsc, watch},
    task::{JoinHandle, JoinSet},
    time::{Duration, timeout},
};
use zeroize::Zeroizing;

pub struct Packet {
    audio: Zeroizing<Vec<u8>>,
    // The changes to the mute when it arrived.
    mute: u64,
}

impl Packet {
    fn new(audio: Vec<u8>, mute: u64) -> Self {
        let audio = Zeroizing::new(audio);
        Self { audio, mute }
    }
}
// Each reader gets its own START acknowledgement. None means it has left.
type Demand = Option<Arc<Start>>;

#[derive(Default)]
struct Start {
    accepted: Notify,
    refused: Notify,
    dictation: Option<Arc<doap::Service>>,
}

impl Start {
    fn notify_one(&self) {
        self.accepted.notify_one();
    }
}

const START: &[u8] = &[
    4, 0, 4, 0, 0x58, 0, 0, 0, 9, 0, 0, 1, 0x82, 0, 0, 0, 4, 0x96, 0,
];
const SESSION_RUNNING: &[u8] = &[4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x32];
const SESSION_STOPPED: &[u8] = &[4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x19];
const STOP: &[u8] = &[4, 0, 4, 0, 0x58, 0, 0, 0, 2, 0, 3, 1];
// After STOP the AirPods can play from only one ear until the A2DP stream restarts.
// LibrePods waits 800 ms before restarting it. docs/microphone.md has the evidence.
const STOP_SETTLE: Duration = Duration::from_secs(1);

pub trait Transport {
    async fn transmit(&self, packet: &[u8]) -> Result<()>;
    /// The pair whose playback to restart after a STOP. None if simulated.
    fn pair(&self) -> Option<bluer::Address> {
        None
    }
}

impl Transport for Link {
    async fn transmit(&self, packet: &[u8]) -> Result<()> {
        self.send(packet).await
    }
    fn pair(&self) -> Option<bluer::Address> {
        Some(self.device.address())
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Off,
    Opening,
    Ready,
    Unmanaged,
    Starting,
    Active,
    Standby,
    /// A routing notification. Capture continues in its current phase.
    DefaultFailed,
    DefaultRestored,
    Failed,
    NoAudio,
}

impl Phase {
    fn terminal(self) -> bool {
        matches!(self, Self::Off | Self::Failed | Self::NoAudio)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Plain,
    Stereo,
}

impl Mode {
    pub fn from_value(value: u8) -> Result<Self> {
        match value {
            1 => Ok(Self::Plain),
            2 => Ok(Self::Stereo),
            _ => anyhow::bail!("Invalid value"),
        }
    }
}

pub enum Request {
    Off,
    Enable,
    KeepStereo,
    Session(Mode),
    Trial { dictation: bool },
}

#[derive(Clone, Copy, Default)]
struct Standby {
    enabled: bool,
    playing: bool,
}

// Scoped to one control link. Only a matching START and STOP can shorten
// the fallback delay. A marker alone never establishes usable audio.
#[derive(Default)]
enum Confirmation {
    #[default]
    Idle,
    Running,
    // Until STOPPED, a late RUNNING can still belong to the previous call.
    Stopping(Option<Arc<Notify>>),
    // Two unanswered STOPs cannot be distinguished on this link.
    Ambiguous,
}

#[derive(Default)]
pub struct Microphone {
    phase: Option<Phase>,
    trial: Option<trial::Trial>,
    stats: Arc<Stats>,
    snapshot: Option<serde_json::Value>,
    session_mode: Option<Mode>,
    worker: Option<Worker>,
    startup: Option<Arc<StartupPackets>>,
    confirmation: Confirmation,
    uncertain_stop: bool,
    stop_sent: bool,
    shutdown_link: Option<Link>,
    reopening: Vec<Reopening>,
    postponed_reopen: Option<bluer::Address>,
    /// Keep stereo awake only while an app is listening.
    silence: JoinSet<()>,
    standby: watch::Sender<Standby>,
    pub card: watch::Sender<Option<u32>>,
    pub default_input: bool,
    pub dictation: bool,
    dictating: Option<Arc<doap::Service>>,
    awaiting_stereo: bool,
    awaiting_input: Option<Arc<Notify>>,
    // A failed mode reset belongs only to the pair that entered dictation.
    pending_resets: std::collections::BTreeSet<bluer::Address>,
    default_failed: bool,
    pub mute: Mute,
    /// Neither AirPod is worn. False until the AirPods report it.
    pub unworn: watch::Sender<bool>,
}

impl Serialize for Microphone {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        let mut state = serializer.serialize_map(None)?;
        if let Some(stats) = &self.snapshot {
            state.serialize_entry("hdMicStats", stats)?;
        }
        if let Some(trial) = &self.trial {
            state.serialize_entry("hdMicTrial", trial)?;
        } else {
            state.serialize_entry("hdMicKeepOn", &self.standby.borrow().enabled)?;
            state.serialize_entry("hdMicDefault", &self.default_input)?;
            state.serialize_entry("hdMicDictation", &self.dictation)?;
        }
        if self.dictating.is_some() && self.phase == Some(Phase::Active) {
            state.serialize_entry("hdMicDictating", &true)?;
        }
        if self.default_failed {
            state.serialize_entry("hdMicDefaultFailed", &true)?;
        }
        self.serialize_phase(&mut state)?;
        if self.requested() {
            state.serialize_entry("hdMicMuted", &self.mute.get())?;
        }
        state.end()
    }
}

struct Worker {
    task: JoinHandle<()>,
    events: mpsc::Receiver<Phase>,
    event_sender: mpsc::WeakSender<Phase>,
    input: mpsc::Sender<Packet>,
    demand: Option<watch::Receiver<Demand>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Worker {
    fn new(
        pair: String,
        protect: Option<bluer::Address>,
        reusable: bool,
        microphone: &Microphone,
    ) -> Self {
        let (input, packets) = mpsc::channel(8);
        // The previous idle transition must be received before another START.
        let (tx, events) = mpsc::channel(1);
        let event_sender = tx.downgrade();
        let (notify, demand) = reusable.then(|| watch::channel(None)).unzip();
        let capture = pipewire::Capture::new(pair, notify, microphone);
        let task = tokio::spawn(async move {
            let result = pipewire::run(packets, tx.clone(), protect, capture).await;
            let phase = match result {
                Ok(phase) => phase,
                Err(error) => {
                    // Only static stage labels, never child output or device data.
                    eprintln!("HD microphone failed: {error}");
                    Phase::Failed
                }
            };
            let _ = tx.send(phase).await;
        });
        Self {
            task,
            events,
            event_sender,
            input,
            demand,
        }
    }

    fn has_consumer(&self) -> bool {
        let reading = self.demand.as_ref().is_none_or(|d| d.borrow().is_some());
        reading && !self.input.is_closed()
    }

    // Both recording paths reserve the only phase slot before publishing demand.
    // Keep it through close so a new START cannot race the final demand check.
    fn close_if_idle(&mut self) -> bool {
        let Some(tx) = self.event_sender.upgrade() else {
            return false;
        };
        let Ok(_slot) = tx.try_reserve() else {
            return false;
        };
        if self.has_consumer() {
            return false;
        }
        self.events.close();
        true
    }
}

impl Microphone {
    // Older widgets cannot start a trial. Keep transmission, stop and failure visible.
    fn serialize_phase<S: serde::ser::SerializeMap>(&self, state: &mut S) -> Result<(), S::Error> {
        let phase = match self.phase {
            Some(Phase::Off) if self.trial.is_some() => None,
            Some(Phase::Standby) => {
                state.serialize_entry("hdMicStandby", &true)?;
                Some(Phase::Active)
            }
            Some(Phase::NoAudio) => {
                state.serialize_entry("hdMicError", "noAudio")?;
                Some(Phase::Failed)
            }
            phase => phase,
        };
        state.serialize_entry("hdMic", &phase)
    }

    pub fn keep_on(&self, enabled: bool) {
        self.standby
            .send_if_modified(|s| std::mem::replace(&mut s.enabled, enabled) != enabled);
    }

    pub fn playing(&self, playing: bool) {
        self.standby
            .send_if_modified(|s| std::mem::replace(&mut s.playing, playing) != playing);
    }

    pub fn demo(&mut self, recording: bool) {
        self.trial = (!recording).then(trial::Trial::default);
        self.phase = Some(Phase::Off);
    }

    // Restoring an input simulates an idle source. Manual starts simulate a call.
    pub fn demo_restore(&mut self, mode: Option<Mode>) {
        if mode.is_some() && self.can_enable() {
            self.session_mode = mode;
            self.phase = Some(Phase::Ready);
        }
    }

    pub async fn available(&mut self, link: &impl Transport, available: bool) -> Result<()> {
        if available {
            if self.phase.is_none()
                && link
                    .pair()
                    .is_some_and(|pair| self.pending_resets.contains(&pair))
            {
                self.reset_dictation(link).await;
                ensure!(!self.uncertain_stop, "Microphone stop not confirmed");
            }
            self.phase.get_or_insert(Phase::Off);
        } else if self.phase.is_some() {
            self.stop(link).await;
            self.phase = None;
            self.trial = None;
        }
        ensure!(!self.uncertain_stop, "Microphone stop not confirmed");
        Ok(())
    }

    /// Notifies the worker only when the answer changes.
    pub fn report_worn(&self, worn: Option<u8>) {
        let unworn = worn == Some(0);
        self.unworn
            .send_if_modified(|last| std::mem::replace(last, unworn) != unworn);
    }

    pub fn offers_setup(&self) -> bool {
        self.phase.is_some() && self.trial.is_none()
    }

    pub fn idle(&self) -> bool {
        self.phase.is_none_or(Phase::terminal)
    }

    // A new control session can recreate a remembered input between calls.
    // It would interrupt a recording or lose an input enabled for this session only.
    pub fn can_refresh_controls(&self, remembered: Option<Mode>) -> bool {
        if self.worker.as_ref().is_some_and(Worker::has_consumer) {
            return false;
        }
        match self.phase {
            Some(Phase::Ready | Phase::Unmanaged) => {
                remembered.is_some() && self.session_mode == remembered
            }
            _ => self.idle(),
        }
    }

    pub fn begin_control_refresh(&mut self) -> bool {
        self.worker.as_mut().is_none_or(Worker::close_if_idle)
    }

    pub fn can_enable(&self) -> bool {
        self.offers_setup() && self.idle()
    }

    /// `pair` is the link and the name shown for its input. None if simulated.
    pub async fn set(&mut self, request: Request, pair: Option<(&Link, &str)>) -> Result<()> {
        self.authorize(&request)?;
        if self.worker.is_none() {
            self.session_mode = match request {
                Request::Session(mode) => Some(mode),
                _ => None,
            };
        }
        let Some((link, name)) = pair else {
            self.mute = Default::default();
            match request {
                Request::Off | Request::KeepStereo => self.disarm(),
                _ => self.phase = Some(Phase::Active),
            }
            return Ok(());
        };
        if matches!(request, Request::Off) {
            self.stop(link).await;
        } else if self.worker.is_none() {
            self.stats = Arc::default();
            self.snapshot = None;
            self.phase = Some(Phase::Opening);
            self.shutdown_link = Some(link.clone());
            self.worker = Some(Worker::new(
                name.to_owned(),
                matches!(
                    request,
                    Request::KeepStereo | Request::Session(Mode::Stereo)
                )
                .then(|| link.device.address()),
                self.session_mode.is_some() || self.trial.is_some(),
                self,
            ));
        }
        Ok(())
    }

    pub fn requested(&self) -> bool {
        matches!(self.phase, Some(Phase::Starting | Phase::Active))
    }

    #[cfg(test)]
    pub(crate) fn capture_for_test(&mut self) {
        self.phase = Some(Phase::Starting);
    }

    fn transmitting(&self) -> bool {
        self.requested() || self.phase == Some(Phase::Standby)
    }

    /// The link of an armed or recording input.
    pub fn link(&self) -> Option<Link> {
        self.shutdown_link.clone()
    }

    /// Forget the link, but keep the playback restarts still due.
    pub fn released(&mut self) -> Self {
        self.resume_postponed_reopening();
        Self {
            reopening: std::mem::take(&mut self.reopening),
            pending_resets: std::mem::take(&mut self.pending_resets),
            mute: self.mute.clone(),
            ..Self::default()
        }
    }

    /// Wait for every playback restart that a new call has not canceled.
    pub async fn finish_reopening(&mut self) {
        Reopening::finish(&mut self.reopening).await;
    }

    fn cancel_reopening(&self, pair: bluer::Address) {
        for reopening in self.reopening.iter().filter(|r| r.pair == pair) {
            reopening.cancel.notify_one();
        }
    }

    // Cancel a pending restart, but wait for an already suspended output.
    async fn postpone_reopening(&mut self, pair: bluer::Address) -> bool {
        self.cancel_reopening(pair);
        let mut canceled = false;
        while let Some(index) = self.reopening.iter().position(|r| r.pair == pair) {
            // Keep the handle available to shutdown until the resume completes.
            canceled |= (&mut self.reopening[index].task).await.unwrap_or(false);
            self.reopening.swap_remove(index);
        }
        canceled
    }

    fn resume_postponed_reopening(&mut self) {
        if let Some(pair) = self.postponed_reopen.take() {
            self.schedule_reopening(pair, None);
        }
    }

    fn schedule_reopening(&mut self, pair: bluer::Address, stopped: Option<Arc<Notify>>) {
        self.cancel_reopening(pair);
        self.reopening.retain(|r| !r.task.is_finished());
        self.reopening.push(Reopening::new(pair, stopped));
    }

    pub fn session_mode(&self) -> Option<Mode> {
        self.session_mode
    }

    pub async fn stop(&mut self, link: &impl Transport) {
        self.session_mode = None;
        self.pause(link).await;
    }

    pub async fn pause(&mut self, link: &impl Transport) {
        self.awaiting_stereo = false;
        self.awaiting_input = None;
        self.default_failed = false;
        self.startup = None;
        if let Some(mut worker) = self.worker.take() {
            worker.task.abort();
            let _ = (&mut worker.task).await;
            self.snapshot_stats();
            self.mute.closed();
        }
        if self.transmitting() {
            self.send_stop(link).await;
        }
        self.shutdown_link = None;
        self.disarm();
    }

    fn disarm(&mut self) {
        if let Some(trial) = &mut self.trial {
            trial.dictation = false;
        }
        self.phase = self.phase.map(|_| Phase::Off);
    }

    async fn reset_dictation(&mut self, link: &impl Transport) {
        self.uncertain_stop = !matches!(
            timeout(Duration::from_millis(500), link.transmit(doap::MODE_OFF)).await,
            Ok(Ok(()))
        );
        if let Some(pair) = link.pair() {
            if self.uncertain_stop {
                self.pending_resets.insert(pair);
            } else {
                self.pending_resets.remove(&pair);
            }
        }
    }

    async fn send_stop(&mut self, link: &impl Transport) {
        if let Some(service) = &self.dictating {
            // Even a refused or unanswered ATT stop needs a mode reset.
            let limit = Duration::from_millis(500);
            let _ = timeout(limit, service.stop()).await;
            self.reset_dictation(link).await;
            self.dictating = None;
            return;
        }
        self.stop_sent = true;
        self.silence = JoinSet::new();
        self.uncertain_stop = !matches!(
            timeout(Duration::from_millis(500), link.transmit(STOP)).await,
            Ok(Ok(()))
        );
        let postponed = self.postponed_reopen.take();
        let active = matches!(self.phase, Some(Phase::Active | Phase::Standby));
        // If capture never ran and STOP failed too, the control channel is gone
        // and playback is intact, unless this call postponed an earlier restart.
        let pair = if self.uncertain_stop && !active {
            postponed
        } else {
            postponed.or_else(|| link.pair())
        };
        let stopped = (matches!(self.confirmation, Confirmation::Running) && !self.uncertain_stop)
            .then(Arc::<Notify>::default);
        self.confirmation = match self.confirmation {
            Confirmation::Stopping(_) | Confirmation::Ambiguous => Confirmation::Ambiguous,
            _ => Confirmation::Stopping(stopped.clone()),
        };
        if let Some(pair) = pair {
            self.schedule_reopening(pair, stopped);
        }
    }

    // A previous connection may have closed before STOP reached the device.
    // Retry only for a valid unsolicited audio stream, once per eligible link.
    pub async fn stop_stray_stream(&mut self, link: &impl Transport) {
        if self.input().recover {
            self.send_stop(link).await;
        }
    }

    pub fn input(&self) -> Input {
        Input {
            awaiting_input: self.awaiting_input.clone(),
            startup: self.startup.clone(),
            mute: self.mute.clone(),
            sender: self
                .worker
                .as_ref()
                .filter(|_| self.requested() && self.dictating.is_none())
                .map(|w| (w.input.clone(), self.stats.clone())),
            recover: self.phase.is_some() && !self.transmitting() && !self.stop_sent,
        }
    }

    // Only the receive runs in select!. A concurrent Bluetooth frame must
    // never cancel a START or STOP halfway through.
    pub async fn changed(&mut self) -> Phase {
        let Some(worker) = &mut self.worker else {
            return std::future::pending().await;
        };
        // A2DP recovery can take seconds. Keep accepting Off, reader
        // departures, ear reports and other session commands while it runs.
        tokio::select! {
            biased;
            phase=worker.events.recv()=>phase.unwrap_or(Phase::Failed),
            ()=Reopening::finish(&mut self.reopening), if self.awaiting_stereo=>Phase::Starting,
            ()=async { self.awaiting_input.as_ref().unwrap().notified().await },
                if self.awaiting_input.is_some()=>Phase::Starting,
        }
    }

    // Both AirPods can come out while a request is queued. A reusable worker then
    // drops it by itself and asks again once one is worn.
    fn wants_audio(&self) -> bool {
        self.worker.as_ref().is_some_and(|worker| {
            worker.has_consumer() && !(worker.demand.is_some() && *self.unworn.borrow())
        })
    }

    async fn start(&mut self, link: &impl Transport) {
        // Ignore stale demand and keep the receiver alive for the terminal event.
        if !self.wants_audio() {
            return;
        }
        let demand = self
            .worker
            .as_ref()
            .and_then(|w| w.demand.as_ref())
            .and_then(|d| d.borrow().clone());
        if let Some(request) = &demand
            && let Some(service) = &request.dictation
        {
            return self.start_dictation(link, request, service).await;
        }
        if let Some(pair) = link.pair()
            && self.postpone_reopening(pair).await
        {
            self.postponed_reopen = Some(pair);
        }
        if self.wants_audio() {
            self.request_audio(link).await;
        } else {
            self.resume_postponed_reopening();
        }
    }

    async fn start_dictation(
        &mut self,
        link: &impl Transport,
        request: &Start,
        service: &Arc<doap::Service>,
    ) {
        if self.phase == Some(Phase::Standby) {
            self.send_stop(link).await;
            self.phase = Some(Phase::Ready);
            if self.uncertain_stop {
                return self.failed_handoff(link).await;
            }
        }
        // Never cancel stereo recovery when changing transports.
        if !self.reopening.is_empty() {
            self.awaiting_stereo = true;
            return;
        }
        if !self.wants_audio() {
            return;
        }
        self.phase = Some(Phase::Starting);
        self.dictating = Some(service.clone());
        if matches!(
            timeout(Duration::from_secs(1), link.transmit(doap::MODE_ON)).await,
            Ok(Ok(()))
        ) {
            request.notify_one();
        } else {
            request.refused.notify_one();
        }
    }

    // STOP was already sent. Withdraw the input without starting another
    // transport if we cannot establish which mode the AirPods are in.
    async fn failed_handoff(&mut self, link: &impl Transport) {
        self.phase = Some(Phase::Ready);
        self.stop(link).await;
        self.phase = Some(Phase::Failed);
    }

    async fn request_audio(&mut self, link: &impl Transport) {
        let started = self
            .worker
            .as_ref()
            .and_then(|w| w.demand.as_ref())
            .and_then(|d| d.borrow().clone());
        let resume = self.phase == Some(Phase::Standby);
        if resume {
            // The previous recording still needs its stereo restart, even
            // if the link fails before the new reader receives a packet.
            self.postponed_reopen = link.pair();
        } else if let Some(input) = &self.shutdown_link {
            // Process queued reports and discard old voice before START.
            // Fresh voice may arrive before the next socket read.
            let changes = self.mute.changes();
            if !input.drained() {
                self.resume_postponed_reopening();
                self.awaiting_input = Some(Arc::default());
                return;
            }
            self.mute.caught_up(changes);
        }
        self.phase = Some(Phase::Starting);
        self.startup = Some(Arc::default());
        if !resume
            && !matches!(
                timeout(Duration::from_secs(1), link.transmit(START)).await,
                Ok(Ok(()))
            )
        {
            self.stop(link).await;
            self.phase = Some(Phase::Failed);
            return;
        }
        if let Some(started) = started {
            started.notify_one();
        }
        if let Some(pair) = link.pair() {
            self.play_silence(pair);
        }
    }

    // Without A2DP packets for about two seconds the AirPods drop part of the
    // microphone audio. docs/microphone.md has the evidence. A failure leaves
    // capture running, and the next START tries again.
    fn play_silence(&mut self, pair: bluer::Address) {
        self.silence.spawn(async move {
            if let Err(error) = pipewire::keep_stereo_awake(pair).await {
                eprintln!("Could not keep playback awake for HD microphone: {error}");
            }
        });
    }

    /// Use the exact session markers only. Media reports can also end in 0x02.
    pub fn uplink_report(&mut self, frame: &[u8]) {
        match (frame, &self.confirmation) {
            (SESSION_RUNNING, Confirmation::Idle)
                if self.transmitting() && self.dictating.is_none() =>
            {
                self.confirmation = Confirmation::Running;
            }
            (SESSION_STOPPED, Confirmation::Running | Confirmation::Stopping(_)) => {
                if let Confirmation::Stopping(Some(signal)) = std::mem::take(&mut self.confirmation)
                {
                    signal.notify_one();
                }
            }
            _ => {}
        }
    }

    fn finish_startup(&mut self, next: Phase) {
        if let Some(packets) = self.startup.take()
            && matches!(
                next,
                Phase::Ready | Phase::Unmanaged | Phase::Failed | Phase::NoAudio
            )
        {
            eprintln!("HD microphone startup: {packets}");
        }
    }

    pub async fn advance(&mut self, next: Phase, link: &impl Transport) {
        if matches!(next, Phase::DefaultFailed | Phase::DefaultRestored) {
            self.default_failed = next == Phase::DefaultFailed;
            return;
        }
        self.snapshot_stats();
        self.finish_startup(next);
        self.awaiting_stereo = false;
        self.awaiting_input = None;
        match next {
            Phase::Starting => return self.start(link).await,
            phase if phase.terminal() => self.stop(link).await,
            Phase::Standby => self.silence = JoinSet::new(),
            Phase::Ready | Phase::Unmanaged if self.transmitting() => {
                let dictation = self.dictating.is_some();
                self.send_stop(link).await;
                if dictation && self.uncertain_stop {
                    return self.failed_handoff(link).await;
                }
            }
            _ => {}
        }
        self.phase = Some(next);
    }
}

/// A playback restart due after a STOP.
struct Reopening {
    pair: bluer::Address,
    cancel: Arc<Notify>,
    // True if canceled before suspension.
    task: JoinHandle<bool>,
}

impl Reopening {
    async fn finish(queue: &mut Vec<Self>) {
        while let Some(reopening) = queue.last_mut() {
            let _ = (&mut reopening.task).await;
            queue.pop();
        }
    }

    fn new(pair: bluer::Address, stopped: Option<Arc<Notify>>) -> Self {
        let cancel = Arc::new(Notify::new());
        let canceled = cancel.clone();
        let task = tokio::spawn(async move {
            let output = tokio::select! {
                biased;
                () = canceled.notified() => return true,
                output = async {
                    if let Some(signal) = stopped {
                        let _ = timeout(STOP_SETTLE, signal.notified()).await;
                    } else {
                        tokio::time::sleep(STOP_SETTLE).await;
                    }
                    audio::open_stereo_output(pair).await
                } => output,
            };
            // Past this point a cancel comes too late: once suspended, the
            // output must also be resumed.
            let reopened = match output {
                Ok(Some(index)) => audio::reopen_output(index).await,
                other => other.map(drop),
            };
            if let Err(error) = reopened {
                eprintln!("Could not restart playback after HD microphone: {error}");
            }
            false
        });
        Self { pair, cancel, task }
    }
}

// Input snapshots are replaced on every select! iteration. Count only the
// current START window, including packets a full decoder queue cannot accept.
#[derive(Default)]
struct StartupPackets {
    received: AtomicU64,
    audio: AtomicU64,
    dropped: AtomicU64,
    control: AtomicU64,
    unknown: AtomicU64,
    first_non_audio: OnceLock<u16>,
    source_02: AtomicU64,
    source_22: AtomicU64,
    session_32: AtomicU64,
    session_19: AtomicU64,
}

impl StartupPackets {
    fn non_audio(&self, packet: &[u8]) {
        let Some([lo, hi, body @ ..]) = packet.strip_prefix(&framing::AUDIO[..4]) else {
            return;
        };
        let opcode = u16::from_le_bytes([*lo, *hi]);
        self.first_non_audio.get_or_init(|| opcode);
        // A 0x0e report ending in 0x02 can also mean media playback.
        // Keep it separate from 0x55 and ignore the six address bytes.
        let counter = match (opcode, body) {
            (0x58, [0, 0, ..]) => &self.control,
            (0x58, _) => &self.unknown,
            (0x0e, [_, _, _, _, _, _, 0x02]) => &self.source_02,
            (0x0e, [_, _, _, _, _, _, 0x22]) => &self.source_22,
            _ if packet == SESSION_RUNNING => &self.session_32,
            _ if packet == SESSION_STOPPED => &self.session_19,
            _ => return,
        };
        counter.fetch_add(1, Relaxed);
    }
}

impl std::fmt::Display for StartupPackets {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "AACP rx={}, 0x58 audio={}, dropped={}, control={}, unknown={}",
            self.received.load(Relaxed),
            self.audio.load(Relaxed),
            self.dropped.load(Relaxed),
            self.control.load(Relaxed),
            self.unknown.load(Relaxed)
        )?;
        if let Some(opcode) = self.first_non_audio.get() {
            write!(out, ", first non-audio opcode=0x{opcode:04x}")?;
        }
        for (marker, counter) in [
            ("0x0e/0x02", &self.source_02),
            ("0x0e/0x22", &self.source_22),
            ("0x55/0x32", &self.session_32),
            ("0x55/0x19", &self.session_19),
        ] {
            let count = counter.load(Relaxed);
            if count > 0 {
                write!(out, ", {marker}={count}")?;
            }
        }
        Ok(())
    }
}

// A snapshot for one select! iteration. A phase change or a user action
// cancels the pending read before this sender can be used again.
pub struct Input {
    awaiting_input: Option<Arc<Notify>>,
    sender: Option<(mpsc::Sender<Packet>, Arc<Stats>)>,
    mute: Mute,
    startup: Option<Arc<StartupPackets>>,
    recover: bool,
}

impl Input {
    pub async fn control(self, link: &Link, frame: &mut [u8]) -> Result<Option<usize>> {
        loop {
            // A slow request can leave audio from before an unmute unread.
            let changes = self.mute.changes();
            if link.drained() {
                self.mute.caught_up(changes);
                if let Some(start) = &self.awaiting_input {
                    start.notify_one();
                }
            }
            let n = link.receive(frame).await?;
            if !self.audio(&frame[..n]) {
                return Ok(Some(n));
            }
            let unexpected = self.unexpected(&frame[..n]);
            zeroize::Zeroize::zeroize(&mut frame[..n]);
            if unexpected {
                return Ok(None);
            }
            tokio::task::yield_now().await;
        }
    }

    fn unexpected(&self, packet: &[u8]) -> bool {
        self.recover && framing::units(packet).is_some()
    }

    fn audio(&self, packet: &[u8]) -> bool {
        if let Some(stats) = &self.startup {
            stats.received.fetch_add(1, Relaxed);
        }
        if !packet.starts_with(&framing::AUDIO) {
            if let Some(stats) = &self.startup {
                stats.non_audio(packet);
            }
            return false;
        }
        let Some((input, totals)) = &self.sender else {
            return true;
        };
        // Never delay control messages for a stalled decoder.
        let sent = input.try_send(Packet::new(packet.to_vec(), self.mute.arriving()));
        if matches!(sent, Err(mpsc::error::TrySendError::Full(_))) {
            totals.aac_drops.fetch_add(1, Relaxed);
        }
        if let Some(stats) = &self.startup {
            stats.audio.fetch_add(1, Relaxed);
            stats.dropped.fetch_add(u64::from(sent.is_err()), Relaxed);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn refresh_controls_preserves_calls_and_session_only_inputs() {
        let saved = Some(Mode::Plain);
        let mut mic = Microphone {
            session_mode: saved,
            ..Default::default()
        };
        assert!(mic.can_refresh_controls(saved)); // No stereo output.
        for phase in [
            Phase::Off,
            Phase::Failed,
            Phase::NoAudio,
            Phase::Ready,
            Phase::Unmanaged,
        ] {
            mic.phase = Some(phase);
            assert!(mic.can_refresh_controls(saved), "{phase:?}");
        }
        assert!(!mic.can_refresh_controls(None));
        for phase in [
            Phase::Opening,
            Phase::Starting,
            Phase::Active,
            Phase::Standby,
        ] {
            mic.phase = Some(phase);
            assert!(!mic.can_refresh_controls(saved), "{phase:?}");
        }
    }

    #[derive(Default)]
    pub(super) struct Radio {
        pub(super) sent: RefCell<Vec<Vec<u8>>>,
        fail: bool,
    }

    impl Transport for Radio {
        async fn transmit(&self, packet: &[u8]) -> Result<()> {
            self.sent.borrow_mut().push(packet.to_vec());
            ensure!(!self.fail);
            Ok(())
        }
    }

    pub(super) fn armed() -> (Microphone, mpsc::Receiver<Packet>) {
        let (input, packets) = mpsc::channel(1);
        let (tx, events) = mpsc::channel(1);
        let worker = Worker {
            task: tokio::spawn(std::future::pending()),
            events,
            event_sender: tx.downgrade(),
            input,
            demand: None,
        };
        (
            Microphone {
                phase: Some(Phase::Ready),
                worker: Some(worker),
                ..Default::default()
            },
            packets,
        )
    }

    #[tokio::test]
    async fn refresh_cannot_interrupt_a_start_queued_before_the_session_reads_it() -> Result<()> {
        let (mut mic, _packets) = armed();
        let (tx, events) = mpsc::channel(1);
        let (demand, requested) = watch::channel(None);
        let worker = mic.worker.as_mut().unwrap();
        worker.events = events;
        worker.event_sender = tx.downgrade();
        worker.demand = Some(requested);
        let saved = Some(Mode::Plain);
        mic.session_mode = saved;
        assert!(mic.can_refresh_controls(saved));

        let slot = tx.try_reserve()?;
        assert!(!mic.begin_control_refresh(), "the worker reserved Starting");
        demand.send_replace(Some(Arc::default()));
        slot.send(Phase::Starting);
        assert!(!mic.can_refresh_controls(saved));
        assert!(!tx.is_closed());

        let phase = mic.changed().await;
        assert_eq!(phase, Phase::Starting);
        assert!(!mic.begin_control_refresh(), "the reader is still waiting");
        let radio = Radio::default();
        mic.advance(phase, &radio).await;
        assert_eq!(*radio.sent.borrow(), [START]);

        demand.send_replace(None);
        mic.advance(Phase::Ready, &radio).await;
        assert!(mic.can_refresh_controls(saved));
        assert!(mic.begin_control_refresh());
        assert!(tx.is_closed());
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn a_mute_outlives_a_lost_link_but_not_the_call() {
        let radio = Radio::default();
        for (pause, muted) in [(9, true), (10, false)] {
            let (mut mic, _packets) = armed();
            mic.advance(Phase::Starting, &radio).await;
            mic.mute.set(true);
            mic.advance(Phase::Failed, &radio).await;
            let mic = mic.released();
            assert!(mic.mute.get());
            tokio::time::advance(Duration::from_secs(pause)).await;
            mic.mute.opened();
            assert_eq!(mic.mute.get(), muted, "{pause} s");
        }
    }

    #[tokio::test]
    async fn startup_distinguishes_media_reports_from_session_markers() {
        let radio = Radio::default();
        let (mut mic, mut packets) = armed();
        let media = [4, 0, 4, 0, 0x0e, 0, 2, 0, 0, 0, 0, 1, 0x02];
        let uplink = [4, 0, 4, 0, 0x0e, 0, 2, 0, 0, 0, 0, 1, 0x22];
        let running = [4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x32];
        let stopped = [4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x19];
        let report = [4, 0, 4, 0, 6, 0, 0, 2];
        let prefix = "AACP rx=1, 0x58 audio=0, dropped=0, control=0, unknown=0";
        let cases = [
            (&media[..], "0x000e, 0x0e/0x02=1"),
            (&uplink[..], "0x000e, 0x0e/0x22=1"),
            (&running[..], "0x0055, 0x55/0x32=1"),
            (&stopped[..], "0x0055, 0x55/0x19=1"),
            (&report[..], "0x0006"),
        ];
        for (frame, expected) in cases {
            mic.advance(Phase::Starting, &radio).await;
            assert!(!mic.input().audio(frame));
            assert_eq!(
                mic.startup.as_ref().unwrap().to_string(),
                format!("{prefix}, first non-audio opcode={expected}")
            );
            assert!(packets.try_recv().is_err());
            assert_eq!(mic.phase, Some(Phase::Starting));
            mic.advance(Phase::Ready, &radio).await;
        }
        assert_eq!(*radio.sent.borrow(), [START, STOP].repeat(cases.len()));
    }

    #[tokio::test]
    async fn startup_counts_only_exact_markers_and_never_logs_the_payload() {
        let radio = Radio::default();
        let (mut mic, _packets) = armed();
        mic.advance(Phase::Starting, &radio).await;
        for frame in [
            &[1, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x32][..],
            &[4, 0, 4, 0, 0x0e],
            &[4, 0, 4, 0, 0x31, 0, 0xab, 0xcd, 0xef],
            &[4, 0, 4, 0, 0x0e, 0, 2, 0, 0, 0, 1, 0x22],
            &[4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x19, 0],
            &[4, 0, 4, 0, 0x55, 0, 1, 0, 0, 0x32],
            &[4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x32],
            &[4, 0, 4, 0, 0x0e, 0, 2, 0, 0, 0, 0, 1, 0x02],
            &[4, 0, 4, 0, 0x0e, 0, 2, 0, 0, 0, 0, 2, 0x02],
            &[4, 0, 4, 0, 0x55, 0, 1, 1, 0, 0x19],
        ] {
            assert!(!mic.input().audio(frame));
        }
        assert_eq!(
            mic.startup.as_ref().unwrap().to_string(),
            "AACP rx=10, 0x58 audio=0, dropped=0, control=0, unknown=0, first non-audio opcode=0x0031, 0x0e/0x02=2, 0x55/0x32=1, 0x55/0x19=1"
        );
        mic.advance(Phase::NoAudio, &radio).await;
        assert_eq!(mic.phase, Some(Phase::NoAudio));
        assert_eq!(*radio.sent.borrow(), [START, STOP]);
    }

    #[tokio::test]
    async fn a_packet_remembers_whether_it_arrived_muted() {
        let (mut mic, mut packets) = armed();
        mic.advance(Phase::Starting, &Radio::default()).await;
        let input = mic.input();
        let mut arrive = || {
            assert!(input.audio(&framing::AUDIO));
            packets.try_recv().unwrap().mute
        };
        for (muted, before, after) in [(false, 0, 0), (true, 0, 1), (true, 1, 1), (false, 1, 2)] {
            mic.mute.set(muted);
            assert_eq!(arrive(), before, "read late");
            mic.mute.caught_up(mic.mute.changes());
            assert_eq!(arrive(), after);
        }
    }

    #[tokio::test]
    async fn startup_packets_include_non_audio_replies_and_queue_drops() {
        let radio = Radio::default();
        let (mut mic, _packets) = armed();
        mic.advance(Phase::Starting, &radio).await;
        assert!(!mic.input().audio(&[4, 0, 4, 0, 9, 0, 0, 0]));
        assert!(!mic.input().audio(&[4, 0, 4, 0, 0x58, 0, 0, 0, 0, 0]));
        assert!(!mic.input().audio(&[4, 0, 4, 0, 0x58, 0, 2, 0]));
        assert!(mic.input().audio(&framing::AUDIO));
        assert!(mic.input().audio(&framing::AUDIO));
        assert_eq!(
            mic.startup.as_ref().unwrap().to_string(),
            "AACP rx=5, 0x58 audio=2, dropped=1, control=1, unknown=1, first non-audio opcode=0x0009"
        );
        mic.advance(Phase::Ready, &radio).await;
        assert!(mic.startup.is_none());
        mic.advance(Phase::Starting, &radio).await;
        assert_eq!(
            mic.startup.as_ref().unwrap().to_string(),
            "AACP rx=0, 0x58 audio=0, dropped=0, control=0, unknown=0"
        );
        mic.advance(Phase::Active, &radio).await;
        assert!(mic.input().startup.is_none());
    }

    #[tokio::test]
    async fn hd_diagnostics_count_queue_drops_without_publishing_each_packet() -> Result<()> {
        let radio = Radio::default();
        let (mut mic, _packets) = armed();
        mic.advance(Phase::Starting, &radio).await;
        mic.input().audio(&framing::AUDIO);
        mic.input().audio(&framing::AUDIO);
        mic.advance(Phase::Active, &radio).await;
        let state = serde_json::to_value(&mic)?;
        assert_eq!(state["hdMicStats"]["aacDrops"], 1);
        mic.input().audio(&framing::AUDIO);
        assert_eq!(serde_json::to_value(&mic)?, state);
        mic.stop(&radio).await;
        assert_eq!(serde_json::to_value(&mic)?["hdMicStats"]["aacDrops"], 2);
        assert!(
            serde_json::to_value(mic.released())?
                .get("hdMicStats")
                .is_none()
        );
        Ok(())
    }

    #[tokio::test]
    async fn one_request_per_consumer_session() {
        let radio = Radio::default();
        let (mut mic, mut packets) = armed();
        assert!(!mic.input().audio(STOP));
        assert!(mic.input().audio(&framing::AUDIO));
        assert!(packets.try_recv().is_err());
        mic.advance(Phase::Starting, &radio).await;
        mic.input().audio(&framing::AUDIO);
        assert!(packets.try_recv().is_ok());
        mic.advance(Phase::Active, &radio).await;
        mic.available(&radio, false).await.unwrap();
        mic.stop(&radio).await;
        assert_eq!(*radio.sent.borrow(), [START, STOP]);
        assert!(packets.is_closed());
        assert_eq!(mic.phase, None);
        assert!(mic.set(Request::Enable, None).await.is_err());
        mic.available(&radio, true).await.unwrap();
        assert_eq!(mic.phase, Some(Phase::Off));
    }

    #[tokio::test]
    async fn closed_input_preserves_the_workers_final_phase() {
        for terminal in [Phase::Failed, Phase::NoAudio, Phase::Off] {
            let radio = Radio::default();
            let (mut mic, packets) = armed();
            let (tx, events) = mpsc::channel(2);
            mic.worker.as_mut().unwrap().events = events;
            tx.send(Phase::Starting).await.unwrap();
            drop(packets);
            tx.send(terminal).await.unwrap();
            drop(tx);
            for _ in 0..2 {
                if mic.worker.is_none() {
                    break;
                }
                let phase = mic.changed().await;
                mic.advance(phase, &radio).await;
            }
            assert_eq!(mic.phase, Some(terminal));
            assert!(radio.sent.borrow().is_empty());
        }
    }

    #[tokio::test]
    async fn stale_demand_and_failed_commands() {
        let radio = Radio {
            fail: true,
            ..Default::default()
        };
        let (mut mic, packets) = armed();
        drop(packets);
        mic.advance(Phase::Starting, &radio).await;
        assert!(radio.sent.borrow().is_empty());
        let (mut mic, _packets) = armed();
        mic.advance(Phase::Starting, &radio).await;
        assert_eq!(mic.phase, Some(Phase::Failed));
        assert!(mic.available(&radio, true).await.is_err());
        assert_eq!(*radio.sent.borrow(), [START, STOP]);
    }

    #[tokio::test]
    async fn recover_only_one_valid_stray_stream_on_an_eligible_link() {
        let radio = Radio::default();
        let mut mic = Microphone::default();
        let mut packet = framing::AUDIO.to_vec();
        packet.resize(22, 0);
        packet.extend([0, 0, 0, 0, 1, 0]);
        assert!(!mic.input().unexpected(&packet));
        mic.available(&radio, true).await.unwrap();
        assert!(!mic.input().unexpected(&packet[..27]));
        assert!(mic.input().unexpected(&packet));
        mic.stop_stray_stream(&radio).await;
        assert!(!mic.input().unexpected(&packet));
        mic.stop_stray_stream(&radio).await;
        assert_eq!(*radio.sent.borrow(), [STOP]);
    }

    #[tokio::test]
    async fn closing_before_demand_never_sends_stop_and_client_exit_disarms() {
        let radio = Radio::default();
        for phase in [Phase::Opening, Phase::Ready] {
            let (mut mic, packets) = armed();
            mic.phase = Some(phase);
            mic.stop(&radio).await;
            assert!(packets.is_closed());
            assert!(radio.sent.borrow().is_empty());
        }
        let (mut mic, _packets) = armed();
        mic.advance(Phase::Starting, &radio).await;
        mic.advance(Phase::Active, &radio).await;
        mic.advance(Phase::Off, &radio).await;
        assert_eq!(*radio.sent.borrow(), [START, STOP]);
        assert_eq!(mic.phase, Some(Phase::Off));
        assert!(!mic.input().recover);
    }
}

#[cfg(test)]
#[path = "../tests/common/playback_reopen.rs"]
mod playback_reopen;

#[cfg(test)]
#[path = "../tests/common/playback_awake.rs"]
mod playback_awake;
