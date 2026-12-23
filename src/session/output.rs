use super::{App, Link, Request, Sink};
use anyhow::Result;
use plasmapods::audio;
use tokio::time::{Duration, timeout};

impl App<'_> {
    pub(super) async fn restore_volume(&mut self) {
        self.playback.cancel_conversation();
        if let Some(worker) = &self.conversation {
            worker.limit(100, false).await
        }
    }

    pub(super) async fn conversation_event(&mut self, frame: &[u8]) {
        let state = &self.state;
        let policy = audio::ConversationPolicy {
            mode: state.duck_mode,
            volume: state.duck,
            resume: state.duck_resume,
        };
        if let Some(speech) = policy.speech(&state.session.device, frame)
            && let Some(worker) = &self.conversation
        {
            let action = self.playback.conversation(self.bus, worker, speech);
            let _ = timeout(Duration::from_secs(2), action).await;
        }
    }

    pub(super) async fn wear_change(
        &mut self,
        address: bluer::Address,
        (before, was_in_case): (Option<u8>, bool),
        pause: bool,
    ) {
        let device = &self.state.session.device;
        let worn = device.worn;
        // Other reports keep the last positions, and the two roles can swap. Neither is a move.
        let put_in_case = !was_in_case && device.other_in_case();
        if before != worn {
            // A session can be ready before it reports wear. Keep the pair through retries until then.
            self.restore.refreshing = None;
            self.playback.cancel_conversation();
        }
        let policy = audio::PausePolicy {
            enabled: pause,
            resume: self.state.resume,
            last_only: self.state.pause_last,
        };
        let change = match (before, worn) {
            // An AirPod in its case no longer holds back the worn one.
            // The first report after a refresh cannot tell whether it has just moved there.
            (Some(_), _) if policy.resume && put_in_case => Some(audio::Wear::Reinserted {
                worn: 1,
                in_case: true,
            }),
            // Only a pause retained across a refresh can resume on the first report.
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
    }

    pub(super) fn sync_audio(&mut self, sink: Option<&Sink>) {
        self.state.default_output = sink.is_some_and(|s| s.default_output);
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
        // Keep the last values after a failed read. The monitor sends no
        // correction if the command left the output unchanged.
        if let Ok(sink) = Sink::monitored(address).await {
            self.sync_audio(sink.as_ref());
        }
    }
}
