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
        // This can arrive before the model, which the policy below needs. An end that comes
        // too early leaves the resume to the first wear report.
        if let [4, 0, 4, 0, 0x4b, 0, _, _, _, status] = frame
            && !matches!(status, 4 | 6 | 7)
        {
            self.playback.follow_conversation();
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
        let change = match (before, worn) {
            // An AirPod in its case no longer holds back the worn one.
            _ if policy.resume && self.state.session.device.other_in_case() => {
                Some(audio::Wear::Reinserted {
                    worn: 1,
                    in_case: true,
                })
            }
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
        self.settle_speech(address, before, worn).await;
    }

    async fn settle_speech(
        &mut self,
        address: bluer::Address,
        before: Option<u8>,
        worn: Option<u8>,
    ) {
        match (before, worn) {
            // The first report on a new control channel tells that the AirPods are still worn.
            (None, Some(1 | 2)) => {
                let resume = self.state.duck_resume;
                let action = self.playback.end_interrupted(self.bus, address, resume);
                let _ = timeout(Duration::from_secs(2), action).await;
            }
            // The same conversation goes on while an AirPod stays in.
            (Some(1 | 2), Some(1 | 2)) => {}
            _ if before != worn => self.playback.cancel_conversation(),
            _ => {}
        }
    }

    pub(super) fn sync_audio(&mut self, sink: Option<&Sink>) {
        // A failed default query says nothing about the live volume or mute state.
        self.state.default_output = match sink {
            Some(output) => output.default_output.unwrap_or(self.state.default_output),
            None => false,
        };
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
