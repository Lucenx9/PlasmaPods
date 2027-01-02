use super::{App, Link, Request, Sink};
use anyhow::Result;
use bluer::Device;
use futures_util::{FutureExt, future::BoxFuture};
use plasmapods::audio;
use tokio::{
    sync::watch,
    time::{Duration, Instant, sleep, sleep_until, timeout},
};

// Let BlueZ finish normal profile setup first, as in Pods 1.0.12.
const PROFILE_GRACE: Duration = Duration::from_secs(8);

#[derive(Default)]
pub(super) struct CardRecovery {
    since: Option<Instant>,
    invalidated: Option<Instant>,
    check: Option<BoxFuture<'static, bool>>,
    request: Option<BoxFuture<'static, ()>>,
}

impl CardRecovery {
    // Removing both buds or a change of interval cancels a pending check.
    pub(super) fn observe(&mut self, since: Option<Instant>) {
        if self.since != since {
            self.since = since;
            self.check = None;
        }
    }

    pub(super) async fn request_profiles(
        &mut self,
        device: &Device,
        output: &watch::Receiver<audio::Output>,
    ) {
        if let Some(request) = &mut self.request {
            request.await;
            self.request = None;
        }
        let Some(at) = self.since else {
            return std::future::pending().await;
        };
        loop {
            let check = self.check.get_or_insert_with(|| {
                confirm(device.clone(), at, self.invalidated == self.since).boxed()
            });
            let ready = check.await;
            self.check = None;
            if output.borrow().card_missing_since != self.since {
                return std::future::pending().await;
            }
            if ready {
                break;
            }
            // A card can reappear without a monitor event. The old observation
            // can no longer justify a request, even if wear changes twice.
            self.invalidated = self.since;
        }

        // Start on this turn, before a later Disconnect can be processed.
        let mut request = connect_profiles(device.clone()).boxed();
        if futures_util::poll!(&mut request).is_pending() {
            self.request = Some(request);
        }
    }
}

async fn confirm(device: Device, since: Instant, restart: bool) -> bool {
    if restart {
        while !matches!(audio::card_missing(device.address()).await, Ok(true)) {
            sleep(PROFILE_GRACE).await;
        }
        sleep(PROFILE_GRACE).await;
    } else {
        sleep_until(since + PROFILE_GRACE).await;
    }
    matches!(audio::card_missing(device.address()).await, Ok(true))
        && matches!(device.is_paired().await, Ok(true))
        && matches!(device.is_connected().await, Ok(true))
}

async fn connect_profiles(device: Device) {
    // Pair::connect would skip a device that already has a Bluetooth connection.
    if !matches!(
        timeout(Duration::from_secs(9), device.connect()).await,
        Ok(Ok(()))
    ) {
        eprintln!("BlueZ could not connect missing audio profiles");
    }
}

impl App<'_> {
    pub(super) fn missing_card_since(
        &self,
        output: &watch::Receiver<audio::Output>,
    ) -> Option<Instant> {
        let pair = self.state.current.as_ref()?;
        let done = self.restore.pairs.get(pair).is_some_and(|p| p.audio_done);
        output
            .borrow()
            .card_missing_since
            .filter(|_| !done && matches!(self.state.session.device.worn, Some(1 | 2)))
    }

    pub(super) async fn restore_volume(&mut self) {
        self.playback.cancel_conversation();
        if let Some(worker) = &self.conversation {
            worker.limit(100, false).await
        }
    }

    // Before identification only continue or end speech from the previous channel.
    async fn early_speech(&mut self, status: u8) {
        match (status, &self.conversation) {
            (1..=3, _) => {
                self.playback.continue_speech(Instant::now());
            }
            (4 | 6..=9, Some(worker)) => worker.limit(100, false).await,
            _ => {}
        }
    }

    pub(super) async fn conversation_event(&mut self, frame: &[u8]) {
        if let [4, 0, 4, 0, 0x4b, 0, _, _, _, status] = frame {
            self.playback.interrupted_speech(*status);
            if self.state.session.device.model.is_none() {
                self.early_speech(*status).await;
            }
        }
        let state = &self.state;
        let policy = audio::ConversationPolicy {
            mode: state.duck_mode,
            volume: state.duck,
            resume: state.duck_resume,
        };
        let Some(speech) = policy.speech(&state.session.device, frame) else {
            return;
        };
        // Apple lowers media here, not calls. While HD captures, the user is talking to
        // an app through the same stereo output. Still restore what was changed before.
        if speech.limit != 100 && state.microphone.requested() {
            return;
        }
        if let Some(worker) = &self.conversation {
            let action = self.playback.conversation(self.bus, worker, speech);
            let _ = timeout(Duration::from_secs(2), action).await;
        }
    }

    fn update_wear_state(&mut self, before: Option<u8>, worn: Option<u8>) {
        if before != worn {
            // A session can be ready before it reports wear. Keep the pair through retries until then.
            self.restore.refreshing = None;
            // Playback can take seconds to react. An audio request must not time out first.
            self.state.microphone.report_worn(worn);
        }
    }

    pub(super) async fn wear_change(
        &mut self,
        address: bluer::Address,
        before: Option<u8>,
        pause: bool,
    ) {
        let worn = self.state.session.device.worn;
        self.update_wear_state(before, worn);
        let policy = audio::PausePolicy {
            enabled: pause,
            resume: self.state.resume,
            last_only: self.state.pause_last,
        };
        if let (None, Some(count)) = (before, worn) {
            self.settle_speech(address, count, policy).await;
        }
        let change = match (before, worn) {
            _ if self.last_worn_can_resume() => Some(audio::Wear::Reinserted {
                worn: 1,
                in_case: true,
            }),
            // Only a pause retained across control channels can resume on the first report.
            (None, Some(count)) if policy.resume => Some(audio::Wear::Reinserted {
                worn: count,
                in_case: false,
            }),
            _ => audio::Wear::with_policy(before, worn, policy),
        };
        if let Some(change) = change {
            let action = self.playback.wear(self.bus, address, change);
            let _ = timeout(Duration::from_secs(2), action).await;
        }
        self.end_unworn_speech(before, worn);
    }

    fn end_unworn_speech(&mut self, before: Option<u8>, worn: Option<u8>) {
        // The same conversation goes on while an AirPod stays in.
        let still_worn = before != Some(0) && matches!(worn, Some(1 | 2));
        if before != worn && !still_worn {
            self.playback.cancel_conversation();
        }
    }

    /// An AirPod in its case no longer holds back the worn one.
    fn last_worn_can_resume(&self) -> bool {
        self.state.resume && self.state.session.device.other_in_case()
    }

    async fn settle_speech(
        &mut self,
        address: bluer::Address,
        worn: u8,
        policy: audio::PausePolicy,
    ) {
        // The report only asks for a pause when the same control channel saw the removal.
        let policy = audio::PausePolicy {
            enabled: self.state.session.pause && !self.last_worn_can_resume(),
            ..policy
        };
        if self.playback.settle_interrupted(worn, policy) {
            let resume = self.state.duck_resume;
            let action = self.playback.end_speech(self.bus, address, resume);
            let _ = timeout(Duration::from_secs(2), action).await;
        }
    }

    pub(super) fn sync_audio(&mut self, sink: Option<&Sink>) {
        // A failed default query can only reuse a Reading for the same output.
        let name = sink.map(Sink::name);
        if self.state.output_name.as_deref() != name {
            self.state.output_name = name.map(str::to_owned);
            self.state.default_output = false;
        }
        if let Some(is_default) = sink.and_then(|s| s.default_output) {
            self.state.default_output = is_default;
        }
        self.state.volume = sink.map(|s| s.volume);
        self.state.muted = sink.is_some_and(|s| s.muted);
        self.state.codec = sink.map(|s| s.codec.clone()).unwrap_or_default();
    }

    pub(super) async fn change_audio(&mut self, req: &Request, link: &Link) -> Result<()> {
        let address = link.device.address();
        if let ("volume", 0..=100, Some(worker)) = (req.key.as_str(), req.value, &self.conversation)
        {
            worker.set_volume(req.value).await?;
        } else {
            Sink::find(address).await?.set(&req.key, req.value).await?;
        }
        self.read_back_audio(address).await;
        Ok(())
    }

    pub(super) async fn read_back_audio(&mut self, address: bluer::Address) {
        // Keep the last values after a failed read. A command that changed
        // nothing may produce no mixer event.
        if let Ok(sink) = Sink::monitored(address).await {
            self.sync_audio(sink.as_ref());
        }
    }
}
