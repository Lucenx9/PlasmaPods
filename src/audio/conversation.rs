use super::{Sink, pactl};
use anyhow::{Context, Result};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Duration, Instant, sleep_until},
};

pub struct Fade {
    original: Sink,
    expected: u32,
    target: u32,
    steps: u32,
}

impl Fade {
    pub fn start(sink: &Sink, limit: u8) -> Option<Self> {
        let expected = sink.raw?;
        let mut fade = Self {
            original: sink.clone(),
            expected,
            target: expected,
            steps: 0,
        };
        fade.target(limit);
        Some(fade)
    }
    pub fn target(&mut self, limit: u8) {
        self.target = self
            .original
            .raw
            .unwrap_or_default()
            .min(u32::from(limit) * 65536 / 100);
        self.steps = 4;
    }
    fn owns(&self, sink: &Sink) -> bool {
        self.original.name == sink.name
            && self.original.index == sink.index
            && sink.raw == Some(self.expected)
    }
    pub fn step(&mut self, sink: &Sink) -> Option<u32> {
        if !self.owns(sink) || self.steps == 0 {
            return None;
        }
        self.expected = (self.expected * (self.steps - 1) + self.target) / self.steps;
        self.steps -= 1;
        Some(self.expected)
    }
    async fn advance(&mut self, address: bluer::Address) -> Result<()> {
        let sink = Sink::find(address).await?;
        let volume = self.step(&sink).context("Volume changed")?;
        if sink.raw != Some(volume) {
            pactl(&[
                "set-sink-volume",
                &sink.index.to_string(),
                &volume.to_string(),
            ])
            .await?;
        }
        Ok(())
    }
    async fn restore(mut self, address: bluer::Address) {
        self.target(100);
        self.steps = 1;
        let _ = self.advance(address).await;
    }
}

enum Update {
    Limit(u8, bool),
    Manual(oneshot::Sender<()>),
}

pub struct Conversation(mpsc::Sender<Update>);
impl Conversation {
    pub fn new(address: bluer::Address) -> Self {
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(run(address, rx));
        Self(tx)
    }
    pub async fn limit(&self, limit: u8, start: bool) {
        let _ = self.0.send(Update::Limit(limit, start)).await;
    }
    // Serialize a slider change after any in-flight pactl request.
    pub async fn manual(&self) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.0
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

    fn set_limit(&mut self, limit: u8) {
        self.fade.target(limit);
        self.restoring = limit == 100;
        self.next = Instant::now();
        self.deadline = self.next + Duration::from_secs(60);
    }

    async fn advance(&mut self, address: bluer::Address) -> bool {
        if self.next >= self.deadline {
            self.set_limit(100)
        }
        if self.fade.advance(address).await.is_err() {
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
                current.set_limit(limit)
            } else if start && let Ok(sink) = Sink::find(address).await {
                *active = Fade::start(&sink, limit).map(Transition::new);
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
