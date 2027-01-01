use super::{Sink, scaled};
use anyhow::{Context, Result, ensure};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Duration, Instant, sleep_until},
};

#[derive(Clone, Copy, Default)]
pub struct ConversationPolicy {
    pub mode: u8,
    pub volume: u8,
    pub resume: bool,
}

impl ConversationPolicy {
    fn permits(self, device: &crate::Device, limit: u8) -> bool {
        if device.conversation_disabled() {
            return false;
        }
        // A retried channel can end or cancel an existing pause before identification.
        // Starting a pause or changing volume still requires a supported model.
        device.supports("conversation")
            || (device.model.is_none() && self.mode == 2 && limit == 100)
    }

    pub fn speech(self, device: &crate::Device, frame: &[u8]) -> Option<super::Speech> {
        let [4, 0, 4, 0, 0x4b, 0, _, _, _, status] = frame else {
            return None;
        };
        let level = if self.mode == 2 { 1 } else { self.volume };
        if level == 0 {
            return None;
        }
        let (limit, resume) = match status {
            1 | 3 => (level, self.resume),
            2 => (((u16::from(level) * 3 / 5) as u8).max(1), self.resume),
            4 | 6 | 7 => (100, self.resume),
            // These can also follow removal or case closure. Restore volume only.
            8 | 9 => (100, false),
            _ => return None,
        };
        self.permits(device, limit).then_some(super::Speech {
            mode: self.mode,
            limit,
            start: *status == 1,
            resume,
        })
    }
}

#[derive(Clone, Copy)]
enum Level {
    Cap(u8),
    Relative(u8),
}

fn restores(level: Level) -> bool {
    matches!(level, Level::Cap(100) | Level::Relative(100))
}

pub struct Fade {
    name: String,
    // None after a mixer error, because the output can be back under another index.
    index: Option<u64>,
    channel_map: Option<String>,
    stereo_a2dp: bool,
    original: [u32; 2],
    expected: u32,
    target: u32,
    steps: u32,
}

impl Fade {
    pub fn start(sink: &Sink, limit: u8) -> Option<Self> {
        Self::begin(sink, Level::Cap(limit))
    }
    fn begin(sink: &Sink, level: Level) -> Option<Self> {
        // Only the headset profile is mono, but a loopback always has two channels.
        let headset = if sink.loopback {
            !sink.stereo_a2dp
        } else {
            sink.channel_map.as_deref() == Some("mono")
        };
        // Apple lowers media here, not calls, and the stereo output can replace the
        // headset profile before its volume could be restored.
        if headset {
            return None;
        }
        let original = sink.raw?;
        let expected = original[0].max(original[1]);
        // Manual changes can lower amplified audio, but never restore it automatically.
        if expected > 65536 {
            return None;
        }
        let mut fade = Self {
            name: sink.name.clone(),
            index: Some(sink.index),
            channel_map: sink.channel_map.clone(),
            stereo_a2dp: sink.stereo_a2dp,
            original,
            expected,
            target: expected,
            steps: 0,
        };
        fade.adjust(level);
        Some(fade)
    }
    pub fn target(&mut self, limit: u8) {
        self.adjust(Level::Cap(limit))
    }
    fn peak(&self) -> u32 {
        self.original[0].max(self.original[1])
    }
    fn at_original(&self) -> bool {
        self.expected == self.peak() && self.target == self.expected
    }
    fn adjust(&mut self, level: Level) {
        let original = self.peak();
        self.target = match level {
            Level::Cap(limit) => original.min(u32::from(limit) * 65536 / 100),
            Level::Relative(percent) => original * u32::from(percent.min(100)) / 100,
        };
        self.steps = 4;
    }
    // Scale from the initial levels each time so rounding never accumulates.
    fn levels(&self, peak: u32) -> [u32; 2] {
        scaled(self.original, peak)
    }
    // The headset profile has its own volume, and its own sink name in PulseAudio.
    // The lowered stereo level returns after the call.
    fn left_stereo(&self, sink: &Sink) -> bool {
        self.stereo_a2dp && !sink.stereo_a2dp
    }
    fn owns(&self, sink: &Sink) -> bool {
        self.name == sink.name
            // A short call can replace the stereo output before the next check.
            && (self.stereo_a2dp || self.index.is_none_or(|index| index == sink.index))
            && self.channel_map == sink.channel_map
            && sink.raw.is_some_and(|raw| self.matches_volume(raw))
    }
    fn matches_volume(&self, raw: [u32; 2]) -> bool {
        let expected = self.levels(self.expected);
        if raw == expected {
            return true;
        }
        if !self.stereo_a2dp || self.original == expected {
            return false;
        }
        // AVRCP carries the louder channel as one 7-bit gain. PipeWire scales
        // both channels by the reported ratio, so the quieter one may round by
        // one unit. Any larger difference is a manual balance change.
        let gain = (self.expected * 127 + 32768) / 65536;
        [gain * 65536 / 127, (gain * 65536 + 63) / 127]
            .into_iter()
            .any(|peak| {
                raw[0].max(raw[1]) == peak
                    && raw
                        .iter()
                        .zip(self.levels(peak))
                        .all(|(r, l)| r.abs_diff(l) <= 1)
            })
    }
    pub fn step(&mut self, sink: &Sink) -> Option<u32> {
        if !self.owns(sink) || self.steps == 0 {
            return None;
        }
        self.index = Some(sink.index);
        self.expected = (self.expected * (self.steps - 1) + self.target) / self.steps;
        self.steps -= 1;
        Some(self.expected)
    }
    // Write the next level. Returns false if this is another output or the level
    // is a newer choice. An error changes nothing, so the step can be retried.
    async fn apply(&mut self, sink: Result<Sink>) -> Result<bool> {
        let previous = (self.expected, self.steps);
        let written = async {
            let sink = sink?;
            ensure!(!self.left_stereo(&sink), "Stereo output unavailable");
            let Some(volume) = self.step(&sink) else {
                return Ok(false);
            };
            sink.set_levels(self.levels(volume)).await?;
            Ok(true)
        }
        .await;
        if written.is_err() {
            (self.expected, self.steps) = previous;
            self.index = None;
        }
        written
    }
    // A dropped link removes the output with the volume still lowered.
    // Keep the fade for the next connection of this pair.
    async fn restore(mut self, address: bluer::Address) -> Option<Self> {
        self.target(100);
        self.steps = 1;
        for _ in 0..2 {
            if self.apply(Sink::find(address).await).await.is_ok() {
                return None;
            }
        }
        Some(self)
    }
}

enum Update {
    Limit(Level, bool),
    Manual(u8, oneshot::Sender<Result<()>>),
    CancelPending,
}

/// Unfinished conversation work carried to the next worker of the same pair.
pub struct Pending {
    fade: Option<Fade>,
    missed: Option<MissedStart>,
}

pub struct Conversation {
    pub address: bluer::Address,
    updates: mpsc::Sender<Update>,
    worker: tokio::task::JoinHandle<Option<Pending>>,
}
impl Conversation {
    pub fn new(address: bluer::Address) -> Self {
        Self::after_restore(address, None)
    }
    pub fn after_restore(
        address: bluer::Address,
        previous: Option<tokio::task::JoinHandle<Option<Pending>>>,
    ) -> Self {
        let (tx, rx) = mpsc::channel(8);
        // A fast reconnect can reuse the same sink. Queue mixer operations
        // behind the old fade without delaying AACP reports or commands.
        let worker = tokio::spawn(async move {
            let pending = match previous {
                Some(restore) => restore.await.ok().flatten(),
                None => None,
            };
            run(address, rx, pending).await
        });
        Self {
            address,
            updates: tx,
            worker,
        }
    }
    pub fn finish(self) -> tokio::task::JoinHandle<Option<Pending>> {
        drop(self.updates);
        self.worker
    }
    pub async fn shutdown(self) {
        let _ = self.finish().await;
    }
    pub async fn limit(&self, limit: u8, start: bool) {
        let _ = self
            .updates
            .send(Update::Limit(Level::Cap(limit), start))
            .await;
    }
    pub async fn relative(&self, percent: u8, start: bool) {
        let _ = self
            .updates
            .send(Update::Limit(Level::Relative(percent), start))
            .await;
    }
    // Serialize a slider change after any in-flight pactl request.
    pub async fn set_volume(&self, volume: u8) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.updates
            .send(Update::Manual(volume, tx))
            .await
            .context(super::AUDIO_UNAVAILABLE)?;
        rx.await.context(super::AUDIO_UNAVAILABLE)?
    }
    pub async fn cancel_pending(&self) {
        let _ = self.updates.send(Update::CancelPending).await;
    }
}

fn stereo_output(sink: &Sink) -> bool {
    if sink.loopback {
        sink.stereo_a2dp
    } else {
        sink.channel_map.as_deref() != Some("mono")
    }
}

// AirPods send nothing while speech goes on, so silence does not mean that it ended.
// Give up on the conversation this long after the last report in case the end was lost.
pub const LOST_END: Duration = Duration::from_secs(5 * 60);
// How long to wait for a missing output or a failing mixer.
const GIVE_UP: Duration = Duration::from_secs(20);
// How often to look for the stereo output while the headset profile is active.
const HEADSET_CHECK: Duration = Duration::from_secs(2);
// How often to look for an output that was missing at speech start.
const OUTPUT_CHECK: Duration = Duration::from_millis(500);

struct MissedStart {
    level: Level,
    deadline: Instant,
    next: Instant,
}

impl MissedStart {
    fn new(level: Level) -> Self {
        let now = Instant::now();
        Self {
            level,
            deadline: now + LOST_END,
            next: now + OUTPUT_CHECK,
        }
    }

    fn refresh(&mut self, level: Level) {
        self.level = level;
        self.deadline = Instant::now() + LOST_END;
    }
}

struct Transition {
    fade: Fade,
    next: Instant,
    deadline: Instant,
    restoring: bool,
    // Set while the mixer fails or the output is missing.
    give_up: Option<Instant>,
}

impl Transition {
    fn new(fade: Fade) -> Self {
        Self::begin(fade, Instant::now() + LOST_END)
    }

    fn begin(fade: Fade, deadline: Instant) -> Self {
        Self {
            fade,
            next: Instant::now(),
            deadline,
            restoring: false,
            give_up: None,
        }
    }

    fn set_limit(&mut self, level: Level) {
        self.fade.adjust(level);
        self.restoring = restores(level);
        self.next = Instant::now();
        self.deadline = self.next + LOST_END;
        self.give_up = None;
    }

    // A new message can cancel this read. Only a write must run to its end.
    async fn due(&self, address: bluer::Address) -> Result<Sink> {
        sleep_until(self.next).await;
        Sink::find(address).await
    }

    // Returns false once there is nothing left to change or restore.
    async fn advance(&mut self, sink: Result<Sink>) -> bool {
        if !self.restoring && self.next >= self.deadline {
            self.set_limit(Level::Cap(100))
        }
        let in_call = sink.as_ref().is_ok_and(|s| self.fade.left_stereo(s));
        let applied = self.fade.apply(sink).await;
        self.next = Instant::now();
        if in_call {
            // A call can last much longer than a mixer failure.
            self.give_up = None;
            self.next += HEADSET_CHECK;
            return true;
        }
        match applied {
            Ok(false) => return false,
            Ok(true) => self.give_up = None,
            Err(_) => return self.retry(),
        }
        if self.fade.steps == 0 {
            self.next = self.deadline;
            return !self.restoring;
        }
        self.next += Duration::from_millis(45);
        true
    }

    // Retry the first failure at once and each later one after half a second.
    fn retry(&mut self) -> bool {
        let Some(give_up) = self.give_up else {
            self.give_up = Some(self.next + GIVE_UP);
            return true;
        };
        let now = self.next;
        self.next += Duration::from_millis(500);
        now < give_up
    }
}

async fn apply_manual(
    active: &mut Option<Transition>,
    missed: &mut Option<MissedStart>,
    address: bluer::Address,
    volume: u8,
    done: oneshot::Sender<Result<()>>,
) {
    let result = async {
        let sink = Sink::find(address).await?;
        sink.set("volume", volume).await?;
        Ok(sink)
    }
    .await;
    // A failed slider edit leaves the previous volume ours to restore.
    // During a call the slider changes only the headset volume.
    let stereo = matches!(&result, Ok(sink) if stereo_output(sink));
    active.take_if(|current| {
        let edited = matches!(&result, Ok(sink) if !current.fade.left_stereo(sink));
        current.fade.index = None;
        edited
    });
    if stereo && result.is_ok() {
        *missed = None;
    }
    let _ = done.send(result.map(drop));
}

async fn apply_limit(
    active: &mut Option<Transition>,
    missed: &mut Option<MissedStart>,
    address: bluer::Address,
    limit: Level,
    start: bool,
) {
    if restores(limit) {
        *missed = None;
    }
    if let Some(current) = active {
        if start || !current.restoring {
            current.set_limit(limit);
        }
        return;
    }
    if start {
        begin_or_miss(active, missed, address, limit).await;
        return;
    }
    if let Some(waiting) = missed {
        waiting.refresh(limit);
    }
}

async fn begin_or_miss(
    active: &mut Option<Transition>,
    missed: &mut Option<MissedStart>,
    address: bluer::Address,
    limit: Level,
) {
    match Sink::find(address).await {
        Ok(sink) => {
            *missed = None;
            *active = Fade::begin(&sink, limit).map(Transition::new);
        }
        Err(_) => *missed = Some(MissedStart::new(limit)),
    }
}

async fn update(
    active: &mut Option<Transition>,
    missed: &mut Option<MissedStart>,
    address: bluer::Address,
    change: Update,
) {
    match change {
        Update::Manual(volume, done) => {
            apply_manual(active, missed, address, volume, done).await;
        }
        Update::Limit(limit, start) => apply_limit(active, missed, address, limit, start).await,
        Update::CancelPending => *missed = None,
    }
}

async fn poll_active(
    current: &mut Transition,
    address: bluer::Address,
    rx: &mut mpsc::Receiver<Update>,
) -> (bool, Option<Update>) {
    // A later cap can still lower this output. Keep the original levels
    // for the ownership check then, without polling the mixer meanwhile.
    let idle = current.fade.at_original();
    tokio::select! {
        // New speech must win over a check that could raise the volume.
        biased;
        change = rx.recv() => (true, change),
        _ = sleep_until(current.deadline), if idle => (false, None),
        sink = current.due(address), if !idle => (current.advance(sink).await, None),
    }
}

fn apply_missed(active: &mut Option<Transition>, sink: &Sink, waiting: &MissedStart) {
    *active =
        Fade::begin(sink, waiting.level).map(|fade| Transition::begin(fade, waiting.deadline));
}

async fn poll_missed(
    active: &mut Option<Transition>,
    waiting: &mut MissedStart,
    address: bluer::Address,
    rx: &mut mpsc::Receiver<Update>,
) -> (bool, Option<Update>) {
    tokio::select! {
        biased;
        change = rx.recv() => (true, change),
        _ = sleep_until(waiting.deadline) => (false, None),
        _ = sleep_until(waiting.next) => {
            waiting.next = Instant::now() + OUTPUT_CHECK;
            if let Ok(sink) = Sink::find(address).await {
                apply_missed(active, &sink, waiting);
                return (false, None);
            }
            (true, None)
        }
    }
}

enum Step {
    Change(Option<Update>),
    Continue,
}

fn finished(change: &Option<Update>, rx: &mpsc::Receiver<Update>) -> bool {
    change.is_some() || rx.is_closed()
}

async fn step_active(
    active: &mut Option<Transition>,
    address: bluer::Address,
    rx: &mut mpsc::Receiver<Update>,
) -> Step {
    let Some(current) = active else {
        return Step::Continue;
    };
    let (keep, change) = poll_active(current, address, rx).await;
    if finished(&change, rx) {
        return Step::Change(change);
    }
    if !keep {
        *active = None;
    }
    Step::Continue
}

async fn step_missed(
    active: &mut Option<Transition>,
    missed: &mut Option<MissedStart>,
    address: bluer::Address,
    rx: &mut mpsc::Receiver<Update>,
) -> Step {
    let Some(waiting) = missed else {
        return Step::Change(rx.recv().await);
    };
    if Instant::now() >= waiting.deadline {
        *missed = None;
        return Step::Continue;
    }
    let (keep, change) = poll_missed(active, waiting, address, rx).await;
    if finished(&change, rx) {
        return Step::Change(change);
    }
    if !keep {
        *missed = None;
    }
    Step::Continue
}

async fn next_update(
    active: &mut Option<Transition>,
    missed: &mut Option<MissedStart>,
    address: bluer::Address,
    rx: &mut mpsc::Receiver<Update>,
) -> Option<Update> {
    loop {
        let step = if active.is_some() {
            step_active(active, address, rx).await
        } else {
            step_missed(active, missed, address, rx).await
        };
        if let Step::Change(change) = step {
            return change;
        }
    }
}

fn carried_fade(carried: Option<Pending>) -> (Option<Transition>, Option<MissedStart>) {
    let Some(Pending { fade, missed }) = carried else {
        return (None, None);
    };
    let active = fade.map(|fade| {
        let mut restore = Transition::new(fade);
        restore.set_limit(Level::Cap(100));
        restore
    });
    let missed = missed.filter(|waiting| Instant::now() < waiting.deadline);
    (active, missed)
}

async fn finish_pending(
    address: bluer::Address,
    ended: bool,
    active: Option<Transition>,
    missed: Option<MissedStart>,
) -> Option<Pending> {
    if let Some(current) = active.filter(|current| !current.fade.at_original()) {
        let fade = current.fade;
        // This connection ended while the previous one was still making its last
        // tries. More of them would only delay a stopping service.
        if ended {
            return Some(Pending {
                fade: Some(fade),
                missed: None,
            });
        }
        return fade.restore(address).await.map(|fade| Pending {
            fade: Some(fade),
            missed: None,
        });
    }
    missed
        .filter(|waiting| Instant::now() < waiting.deadline)
        .map(|missed| Pending {
            fade: None,
            missed: Some(missed),
        })
}

async fn run(
    address: bluer::Address,
    mut rx: mpsc::Receiver<Update>,
    carried: Option<Pending>,
) -> Option<Pending> {
    let ended = rx.is_closed();
    let (mut active, mut missed) = carried_fade(carried);
    while let Some(change) = next_update(&mut active, &mut missed, address, &mut rx).await {
        // Queued speech must not delay the final restore with more mixer checks.
        if rx.is_closed() && matches!(change, Update::Limit(..)) {
            continue;
        }
        update(&mut active, &mut missed, address, change).await;
        active.take_if(|current| current.restoring && current.fade.at_original());
    }
    finish_pending(address, ended, active, missed).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn output(protocol: &str) -> Sink {
        let data = json!({
            "index": 42, "name": "bluez_output.00_11_22_33_44_55.1", "mute": false,
            "properties": {"bluetooth.protocol": protocol}, "channel_map": "front-left,front-right",
            "volume": {"front-left": {"value": 40000}, "front-right": {"value": 40000}}
        });
        Sink::select(&[data], "00:11:22:33:44:55").unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn a_long_call_keeps_the_restore_and_a_later_loss_still_ends_it() {
        let fade = Fade::start(&output("a2dp_sink"), 25).unwrap();
        let mut restore = Transition::new(fade);
        restore.set_limit(Level::Cap(100));
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(44) {
            sleep_until(restore.next).await;
            assert!(restore.advance(Ok(output("headset"))).await);
        }
        // The speech deadline passes while the output is missing.
        let lost = Instant::now();
        while restore.advance(Err(anyhow::anyhow!("missing"))).await {
            sleep_until(restore.next).await;
        }
        assert!(lost.elapsed() < GIVE_UP + HEADSET_CHECK);
    }

    #[tokio::test(start_paused = true)]
    async fn a_late_output_keeps_the_last_speech_deadline() {
        let waiting = MissedStart::new(Level::Cap(25));
        tokio::time::advance(Duration::from_secs(4 * 60)).await;
        let mut active = None;
        apply_missed(&mut active, &output("a2dp_sink"), &waiting);
        let started = active.expect("stereo output should start the fade");
        assert_eq!(
            started.deadline, waiting.deadline,
            "discovering the output extended the lost-end timeout"
        );
        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(Instant::now() >= started.deadline);
    }
}
