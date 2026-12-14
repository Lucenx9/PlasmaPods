//! Experimental 0x58 uplink. The selected ear (command 0x01) is independent
//! of the transport. Only an explicit per-pair choice survives a reconnect.
mod autoswitch;
mod framing;
mod pipewire;
use crate::bluetooth::Link;
use anyhow::{Result, ensure};
use serde::Serialize;
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{Duration, timeout},
};
use zeroize::Zeroizing;

type Packet = Zeroizing<Vec<u8>>;

const START: &[u8] = &[
    4, 0, 4, 0, 0x58, 0, 0, 0, 9, 0, 0, 1, 0x82, 0, 0, 0, 4, 0x96, 0,
];
const STOP: &[u8] = &[4, 0, 4, 0, 0x58, 0, 0, 0, 2, 0, 3, 1];

pub trait Transport {
    async fn transmit(&self, packet: &[u8]) -> Result<()>;
}

impl Transport for Link {
    async fn transmit(&self, packet: &[u8]) -> Result<()> {
        self.send(packet).await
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
    Failed,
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
}

#[derive(Default, Serialize)]
pub struct Microphone {
    #[serde(rename = "hdMic")]
    phase: Option<Phase>,
    #[serde(skip)]
    worker: Option<Worker>,
    #[serde(skip)]
    uncertain_stop: bool,
    #[serde(skip)]
    stop_sent: bool,
    #[serde(skip)]
    shutdown_link: Option<Link>,
}

struct Worker {
    task: JoinHandle<()>,
    events: mpsc::Receiver<Phase>,
    input: mpsc::Sender<Packet>,
    demand: Option<watch::Receiver<bool>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Worker {
    fn new(protect: Option<bluer::Address>, reusable: bool) -> Self {
        let (input, packets) = mpsc::channel(8);
        // The previous idle transition must be received before another START.
        let (tx, events) = mpsc::channel(1);
        let (notify, demand) = reusable.then(|| watch::channel(false)).unzip();
        let task = tokio::spawn(async move {
            let result = pipewire::run(packets, tx.clone(), protect, notify).await;
            let phase = match result {
                Ok(()) => Phase::Off,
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
            input,
            demand,
        }
    }

    fn has_consumer(&self) -> bool {
        !self.input.is_closed() && self.demand.as_ref().is_none_or(|demand| *demand.borrow())
    }
}

impl Microphone {
    pub fn demo(&mut self) {
        self.phase = Some(Phase::Off);
    }

    pub async fn available(&mut self, link: &impl Transport, available: bool) -> Result<()> {
        if available {
            self.phase.get_or_insert(Phase::Off);
        } else if self.phase.is_some() {
            self.stop(link).await;
            self.phase = None;
        }
        ensure!(!self.uncertain_stop, "Microphone stop not confirmed");
        Ok(())
    }

    pub fn offered(&self) -> bool {
        self.phase.is_some()
    }

    pub fn can_enable(&self) -> bool {
        matches!(self.phase, Some(Phase::Off | Phase::Failed))
    }

    pub async fn set(&mut self, request: Request, link: Option<&Link>) -> Result<()> {
        ensure!(self.phase.is_some(), "Command unavailable");
        let Some(link) = link else {
            self.phase = Some(if matches!(request, Request::Enable) {
                Phase::Active
            } else {
                Phase::Off
            });
            return Ok(());
        };
        if matches!(request, Request::Off) {
            self.stop(link).await;
        } else if self.worker.is_none() {
            self.phase = Some(Phase::Opening);
            self.shutdown_link = Some(link.clone());
            self.worker = Some(Worker::new(
                matches!(
                    request,
                    Request::KeepStereo | Request::Session(Mode::Stereo)
                )
                .then(|| link.device.address()),
                matches!(request, Request::Session(_)),
            ));
        }
        Ok(())
    }

    fn requested(&self) -> bool {
        matches!(self.phase, Some(Phase::Starting | Phase::Active))
    }

    pub async fn shutdown(&mut self) {
        if let Some(link) = self.shutdown_link.take() {
            self.stop(&link).await;
        }
    }

    pub async fn stop(&mut self, link: &impl Transport) {
        if let Some(mut worker) = self.worker.take() {
            worker.task.abort();
            let _ = (&mut worker.task).await;
        }
        if self.requested() {
            self.send_stop(link).await;
        }
        self.shutdown_link = None;
        self.phase = self.phase.map(|_| Phase::Off);
    }

    async fn send_stop(&mut self, link: &impl Transport) {
        self.stop_sent = true;
        self.uncertain_stop = !matches!(
            timeout(Duration::from_millis(500), link.transmit(STOP)).await,
            Ok(Ok(()))
        );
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
            sender: self
                .worker
                .as_ref()
                .filter(|_| self.requested())
                .map(|w| w.input.clone()),
            recover: self.phase.is_some() && !self.requested() && !self.stop_sent,
        }
    }

    // Only the receive runs in select!. A concurrent Bluetooth frame must
    // never cancel a START or STOP halfway through.
    pub async fn changed(&mut self) -> Phase {
        match &mut self.worker {
            Some(worker) => worker.events.recv().await.unwrap_or(Phase::Failed),
            None => std::future::pending().await,
        }
    }

    async fn start(&mut self, link: &impl Transport) {
        // Ignore stale demand and keep the receiver alive for the terminal event.
        if !self.worker.as_ref().is_some_and(Worker::has_consumer) {
            return;
        }
        self.phase = Some(Phase::Starting);
        if !matches!(
            timeout(Duration::from_secs(1), link.transmit(START)).await,
            Ok(Ok(()))
        ) {
            self.stop(link).await;
            self.phase = Some(Phase::Failed);
        }
    }

    pub async fn advance(&mut self, next: Phase, link: &impl Transport) {
        match next {
            Phase::Starting => return self.start(link).await,
            Phase::Off | Phase::Failed => self.stop(link).await,
            Phase::Ready | Phase::Unmanaged if self.requested() => self.send_stop(link).await,
            _ => {}
        }
        self.phase = Some(next);
    }
}

// A snapshot for one select! iteration. A phase change or a user action
// cancels the pending read before this sender can be used again.
pub struct Input {
    sender: Option<mpsc::Sender<Packet>>,
    recover: bool,
}

impl Input {
    pub async fn control(self, link: &Link, frame: &mut [u8]) -> Result<Option<usize>> {
        loop {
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
        if !packet.starts_with(&framing::AUDIO) {
            return false;
        }
        if let Some(input) = &self.sender {
            // Never delay control messages for a stalled decoder.
            let _ = input.try_send(Zeroizing::new(packet.to_vec()));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Radio {
        sent: RefCell<Vec<Vec<u8>>>,
        fail: bool,
    }

    impl Transport for Radio {
        async fn transmit(&self, packet: &[u8]) -> Result<()> {
            self.sent.borrow_mut().push(packet.to_vec());
            ensure!(!self.fail);
            Ok(())
        }
    }

    fn armed() -> (Microphone, mpsc::Receiver<Packet>) {
        let (input, packets) = mpsc::channel(1);
        let (_, events) = mpsc::channel(1);
        let worker = Worker {
            task: tokio::spawn(std::future::pending()),
            events,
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
        for terminal in [Phase::Failed, Phase::Off] {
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
