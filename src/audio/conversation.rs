use super::{Sink, pactl};
use anyhow::{Context, Result};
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
    pub fn speech(self, device: &crate::Device, frame: &[u8]) -> Option<super::Speech> {
        let [4, 0, 4, 0, 0x4b, 0, _, _, _, status] = frame else {
            return None;
        };
        let level = if self.mode == 2 { 1 } else { self.volume };
        if level == 0 || !device.supports("conversation") {
            return None;
        }
        if device.conversation_disabled() {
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
        Some(super::Speech {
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

pub struct Fade {
    original: Sink,
    expected: u32,
    target: u32,
    steps: u32,
}

impl Fade {
    pub fn start(sink: &Sink, limit: u8) -> Option<Self> {
        Self::begin(sink, Level::Cap(limit))
    }
    fn begin(sink: &Sink, level: Level) -> Option<Self> {
        let [first, second] = sink.raw?;
        let expected = first.max(second);
        let mut fade = Self {
            original: sink.clone(),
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
    fn adjust(&mut self, level: Level) {
        let [first, second] = self.original.raw.unwrap_or_default();
        let original = first.max(second);
        self.target = match level {
            Level::Cap(limit) => original.min(u32::from(limit) * 65536 / 100),
            Level::Relative(percent) => original * u32::from(percent.min(100)) / 100,
        };
        self.steps = 4;
    }
    // Scale from the initial levels each time so rounding never accumulates.
    fn levels(&self, peak: u32) -> [u32; 2] {
        let levels = self.original.raw.unwrap_or_default();
        let original = levels[0].max(levels[1]).max(1);
        levels.map(|level| (u64::from(level) * u64::from(peak) / u64::from(original)) as u32)
    }
    fn owns(&self, sink: &Sink) -> bool {
        self.original.name == sink.name
            && self.original.index == sink.index
            && self.original.channel_map == sink.channel_map
            && sink.raw.is_some_and(|raw| self.matches_volume(raw))
    }
    fn matches_volume(&self, raw: [u32; 2]) -> bool {
        let expected = self.levels(self.expected);
        if raw == expected {
            return true;
        }
        if !self.original.stereo_a2dp || self.original.raw == Some(expected) {
            return false;
        }
        // Accept only this write's 7-bit AVRCP level, truncated or rounded on readback.
        let gains = expected.map(|level| (level * 127 + 32768) / 65536);
        raw == gains.map(|gain| gain * 65536 / 127)
            || raw == gains.map(|gain| (gain * 65536 + 63) / 127)
    }
    pub fn step(&mut self, sink: &Sink) -> Option<u32> {
        if !self.owns(sink) || self.steps == 0 {
            return None;
        }
        self.expected = (self.expected * (self.steps - 1) + self.target) / self.steps;
        self.steps -= 1;
        Some(self.expected)
    }
    async fn advance(&mut self, address: bluer::Address) -> bool {
        // Retry one mixer failure against a fresh output and the last successful
        // level. A different output or a manual volume change ends the fade.
        let previous = (self.expected, self.steps);
        match self.try_advance(address).await {
            Ok(owned) => owned,
            Err(_) => {
                (self.expected, self.steps) = previous;
                self.try_advance(address).await.unwrap_or(false)
            }
        }
    }

    async fn try_advance(&mut self, address: bluer::Address) -> Result<bool> {
        let sink = Sink::find(address).await?;
        let Some(volume) = self.step(&sink) else {
            return Ok(false);
        };
        let levels = self.levels(volume);
        if sink.raw != Some(levels) {
            let index = sink.index.to_string();
            let [first, second] = levels.map(|level| level.to_string());
            let args = ["set-sink-volume", &index, &first, &second];
            pactl(if first == second { &args[..3] } else { &args }).await?;
        }
        Ok(true)
    }
    async fn restore(mut self, address: bluer::Address) {
        self.target(100);
        self.steps = 1;
        let _ = self.advance(address).await;
    }
}

enum Update {
    Limit(Level, bool),
    Manual(oneshot::Sender<()>),
}

pub struct Conversation {
    pub(super) address: bluer::Address,
    updates: mpsc::Sender<Update>,
    worker: tokio::task::JoinHandle<()>,
}
impl Conversation {
    pub fn new(address: bluer::Address) -> Self {
        let (tx, rx) = mpsc::channel(8);
        let worker = tokio::spawn(run(address, rx));
        Self {
            address,
            updates: tx,
            worker,
        }
    }
    pub async fn shutdown(self) {
        drop(self.updates);
        let _ = self.worker.await;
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
    pub async fn manual(&self) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.updates
            .send(Update::Manual(tx))
            .await
            .context("Audio output unavailable")?;
        Ok(rx.await?)
    }
}

struct Transition {
    fade: Fade,
    next: Instant,
    deadline: Instant,
    restoring: bool,
}

impl Transition {
    fn new(fade: Fade) -> Self {
        let next = Instant::now();
        Self {
            fade,
            next,
            deadline: next + Duration::from_secs(60),
            restoring: false,
        }
    }

    fn set_limit(&mut self, level: Level) {
        self.fade.adjust(level);
        self.restoring = matches!(level, Level::Cap(100) | Level::Relative(100));
        self.next = Instant::now();
        self.deadline = self.next + Duration::from_secs(60);
    }

    async fn advance(&mut self, address: bluer::Address) -> bool {
        if self.next >= self.deadline {
            self.set_limit(Level::Cap(100))
        }
        if !self.fade.advance(address).await {
            return false;
        }
        if self.fade.steps == 0 {
            self.next = self.deadline;
            return !self.restoring;
        }
        self.next = Instant::now() + Duration::from_millis(45);
        true
    }
}

async fn update(active: &mut Option<Transition>, address: bluer::Address, change: Update) {
    match change {
        Update::Manual(done) => {
            *active = None;
            let _ = done.send(());
        }
        Update::Limit(limit, start) => {
            if let Some(current) = active {
                if start || !current.restoring {
                    current.set_limit(limit)
                }
            } else if start && let Ok(sink) = Sink::find(address).await {
                *active = Fade::begin(&sink, limit).map(Transition::new);
            }
        }
    }
}

async fn run(address: bluer::Address, mut rx: mpsc::Receiver<Update>) {
    let mut active: Option<Transition> = None;
    loop {
        let change = if let Some(current) = &mut active {
            tokio::select! {
                change=rx.recv()=>change,
                _=sleep_until(current.next)=>{
                    if !current.advance(address).await {active=None}
                    continue
                }
            }
        } else {
            rx.recv().await
        };
        let Some(change) = change else { break };
        update(&mut active, address, change).await;
    }
    if let Some(current) = active {
        current.fade.restore(address).await
    }
}
