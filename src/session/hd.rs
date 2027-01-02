use super::{
    App, Duration, Instant, Link, Request,
    audio::{Output, Sink},
    watch,
};
use crate::microphone::{Mode, Phase, Request as HdRequest};
use anyhow::{Context, Result, ensure};
use plasmapods::Press;

impl App<'_> {
    pub(super) async fn choose_microphone_side(
        &mut self,
        side: u8,
        link: Option<&Link>,
    ) -> Result<()> {
        let address = self.preference_key().context("Device unavailable")?;
        self.control("microphone", side, link).await?;
        self.pair_restore().microphone_done = true;
        let saved = if self.state.microphone_side == Some(side) {
            Ok(())
        } else {
            let mut next = self.prefs.clone();
            next.set_microphone_side(address, side);
            self.commit_preferences(next)
        };
        self.state
            .session
            .report_control_save("microphone", side, saved);
        Ok(())
    }

    // Returns false when the saved side could not be sent.
    pub(super) async fn restore_microphone_side(&mut self, link: Option<&Link>) -> bool {
        // Only replay an explicit choice. Automatic is the fallback when
        // neither the device nor the user has supplied a side.
        let Some(side) = self.state.microphone_side else {
            return true;
        };
        let device = &self.state.session.device;
        if !device.supports("microphone") || device.settings.get("microphone") == Some(&side) {
            return true;
        }
        self.control("microphone", side, link).await.is_ok()
    }

    // A matching Reading ends the retry of a side that failed to send.
    pub(super) fn settle_microphone_side(&mut self) {
        let reported = self.state.session.device.settings.get("microphone");
        if reported.is_some() && reported == self.state.microphone_side.as_ref() {
            self.pair_restore().microphone_done = true;
        }
    }

    // The pair is selected before its model is known. Only a recording model
    // gets an automatic input. Other models still require a manual trial.
    pub(super) fn initialize_hd(&mut self) {
        if !self.state.session.device.model.is_some_and(|m| m.recording) {
            return;
        }
        if let Some(key) = self.preference_key()
            && self.prefs.initialize_hd(key)
        {
            self.apply_preferences();
            self.state.wait_for_ear_report();
        }
    }

    pub(super) async fn advance_hd(
        &mut self,
        phase: Phase,
        link: &Link,
        sink: &watch::Receiver<Output>,
    ) {
        let playback = sink
            .borrow()
            .sink
            .as_ref()
            .map_or("unknown", |s| s.playback);
        match phase {
            Phase::Starting => self.state.hd_playback = playback,
            Phase::NoAudio if !self.state.microphone.requested() => {
                eprintln!("HD microphone startup: START not sent")
            }
            Phase::NoAudio => {
                let mtu = link
                    .receive_mtu()
                    .map_or_else(|| "unknown".to_owned(), |bytes| bytes.to_string());
                eprintln!(
                    "HD microphone A2DP: start={}, timeout={playback}, AACP receive MTU={mtu}",
                    self.state.hd_playback
                );
            }
            _ => {}
        }
        self.state.microphone.advance(phase, link).await;
        self.hold_conversation_for_hd().await;
    }

    pub(super) async fn hold_conversation_for_hd(&mut self) {
        if self.state.microphone.requested()
            && let Some(worker) = &self.conversation
        {
            worker.cancel_pending().await;
        }
    }

    /// Turns on HD when it is due, and keeps the stem press in step with recording.
    pub(super) async fn sync_hd(&mut self, link: &Link, pending: &mut bool) -> Result<()> {
        if let Some(mode) = self.state.due_hd(pending) {
            self.state
                .microphone
                .set(HdRequest::Session(mode), Some((link, &self.state.name)))
                .await?;
        }
        self.state.sync_mute_press(link).await;
        Ok(())
    }

    // An absent record (e.g. just after Forget pair) would enable HD next time.
    // A failed opt-out also needs a retry, even if HD is already off in memory.
    fn needs_hd_opt_out(&self) -> bool {
        self.preference_key().is_some_and(|key| {
            self.prefs.hd_opt_out_unsaved(&key)
                || (self.state.microphone.offers_setup() && self.prefs.is_new_pair(&key))
        })
    }

    pub(super) fn remember_hd(&mut self, mode: Option<Mode>) -> Result<()> {
        if mode == self.state.remembered_hd && !self.needs_hd_opt_out() {
            return Ok(());
        }
        let address = self.preference_key().context("Device unavailable")?;
        let mut next = self.prefs.clone();
        next.remember_hd(address, mode);
        self.save_hd_choice(next, mode.is_some())
    }

    pub(super) fn keep_microphone_on(&mut self, value: u8) -> Result<()> {
        ensure!(
            value == 0 || self.state.microphone.offers_setup(),
            "Command unavailable"
        );
        let mut next = self.prefs.clone();
        let address = self.preference_key().context("Device unavailable")?;
        next.keep_microphone_on(address, value)?;
        self.save_hd_choice(next, value == 1)
    }

    pub(super) fn dictation(&mut self, value: u8) -> Result<()> {
        ensure!(self.state.microphone.can_enable(), "Command unavailable");
        let address = self.preference_key().context("Device unavailable")?;
        let mut next = self.prefs.clone();
        next.dictation(address, value)?;
        self.save_hd_choice(next, value == 1)
    }

    pub(super) fn default_input(&mut self, value: u8) -> Result<()> {
        ensure!(self.state.microphone.can_enable(), "Command unavailable");
        let address = self.preference_key().context("Device unavailable")?;
        let mut next = self.prefs.clone();
        next.default_input(address, value)?;
        self.save_hd_choice(next, value == 1)
    }

    fn save_hd_choice(&mut self, mut next: super::Preferences, enabling: bool) -> Result<()> {
        if enabling {
            return self.commit_preferences(next);
        }
        // An opt-out holds for this connection even if it cannot be saved.
        let saved = self.save_preferences(&mut next);
        self.prefs = next;
        self.apply_preferences();
        saved
    }

    pub(super) fn confirm_hd(&mut self, remember: bool, value: u8) -> Result<Mode> {
        ensure!(self.state.microphone.can_enable(), "Command unavailable");
        const STEREO_WITHOUT_STANDBY: u8 = 3;
        const STEREO_WITH_STANDBY: u8 = 4;
        // Reject stale prompts after another widget has saved a choice for this pair.
        if matches!(value, STEREO_WITHOUT_STANDBY | STEREO_WITH_STANDBY) {
            ensure!(self.state.hd_offer_standby, "Command unavailable");
            let address = self.preference_key().context("Device unavailable")?;
            let mut next = self.prefs.clone();
            next.keep_microphone_on(address.clone(), u8::from(value == STEREO_WITH_STANDBY))?;
            next.remember_hd(address, remember.then_some(Mode::Stereo));
            self.commit_preferences(next)?;
            return Ok(Mode::Stereo);
        }
        let mode = Mode::from_value(value)?;
        self.remember_hd(remember.then_some(mode))?;
        Ok(mode)
    }

    // On older models, stopping a trial and forgetting an old choice are separate actions.
    fn should_forget_hd(&self) -> bool {
        !self.state.microphone.trial_active()
            && (self.state.remembered_hd.is_some() || self.needs_hd_opt_out())
    }

    // Always shut down capture, even if saving the opt-out fails.
    async fn stop_and_forget_hd(&mut self, link: Option<&Link>) -> Result<()> {
        if self.state.demo {
            self.state.microphone.set(HdRequest::Off, None).await?;
        } else {
            self.state
                .microphone
                .stop(link.context("Device unavailable")?)
                .await;
        }
        self.remember_hd(None)
    }

    pub(super) async fn hd_request(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        let connected = link.is_some() || self.state.demo;
        let request = match (req.key.as_str(), req.value) {
            ("hdMic", 0) if self.should_forget_hd() => return self.stop_and_forget_hd(link).await,
            ("hdMic", 0) => HdRequest::Off,
            ("tryHD", value) if connected => self.state.microphone.trial_request(value)?,
            // Older clients only granted permission for one call.
            ("hdMic", 1) => HdRequest::Enable,
            ("hdMicStereo", 1) if link.is_some() => HdRequest::KeepStereo,
            ("sessionHD" | "rememberHD", value) if connected => {
                HdRequest::Session(self.confirm_hd(req.key == "rememberHD", value)?)
            }
            ("hdMicMute", value @ 0..=1) => {
                ensure!(self.state.microphone.requested(), "Command unavailable");
                self.state.microphone.mute.set(value == 1);
                return Ok(());
            }
            _ => anyhow::bail!("Command unavailable"),
        };
        let pair = link.map(|link| (link, self.state.name.as_str()));
        self.state.microphone.set(request, pair).await
    }

    /// Whether the frame was a press on the stem.
    pub(super) async fn press(&mut self, address: bluer::Address, frame: &[u8]) -> bool {
        if self.state.mute_by_press(frame) {
            return true;
        }
        let Some(press) = self.state.session.device.press(frame) else {
            return false;
        };
        let skip = self.playback.skip(self.bus, address, press);
        let _ = tokio::time::timeout(Duration::from_secs(2), skip).await;
        true
    }
}

impl super::State {
    pub(super) async fn refresh_hd_output(
        &mut self,
        link: &impl crate::microphone::Transport,
        output: &watch::Receiver<Output>,
        losses: &mut u64,
        pending: &mut bool,
    ) -> Result<()> {
        let (stereo, observed) = {
            let current = output.borrow();
            let card = current.sink.as_ref().and_then(|sink| sink.device_id);
            self.microphone
                .card
                .send_if_modified(|old| std::mem::replace(old, card) != card);
            self.microphone
                .playing(self.playback_holds_hd(current.sink.as_ref()));
            (current.stereo(), current.stereo_losses)
        };
        // A loss during a blocking request still ends session-only HD, even
        // when stereo has already returned by the time the request fails.
        if observed != *losses {
            *losses = observed;
            self.refresh_microphone(link, false).await?;
            *pending = true;
        }
        self.refresh_microphone(link, stereo).await
    }

    /// Whether standby waits for this output to stop playing, so that the stereo restart
    /// after it does not interrupt the music.
    pub(super) fn playback_holds_hd(&self, output: Option<&Sink>) -> bool {
        let model = self.session.device.model;
        output.is_some_and(|sink| sink.playback == "running")
            && !model.is_some_and(|model| model.recording_degrades_playback())
    }

    pub(super) async fn refresh_microphone(
        &mut self,
        link: &impl crate::microphone::Transport,
        stereo: bool,
    ) -> Result<()> {
        let model = self
            .session
            .device
            .model
            .filter(|_| stereo && self.session.status == "ready");
        self.microphone.report_worn(self.session.device.worn);
        self.microphone.available(link, model.is_some()).await?;
        if model.is_some_and(|model| !model.recording) {
            self.microphone.offer_trial();
        }
        Ok(())
    }

    pub(super) fn wait_for_ear_report(&mut self) {
        self.hd_ear_deadline = self
            .remembered_hd
            .map(|_| Instant::now() + Duration::from_secs(3));
    }

    fn mute_press(&self) -> Press {
        let saved = self.saved_controls.get("calls").copied();
        self.session.device.mute_press(saved)
    }

    /// Whether a press on the stem changed the mute.
    pub(super) fn mute_by_press(&mut self, frame: &[u8]) -> bool {
        let Some(press) = self.session.device.reported_press(frame) else {
            return false;
        };
        if self.microphone.requested() {
            let mutes = press == self.mute_press();
            if mutes {
                self.microphone.mute.press();
            }
            return mutes;
        }
        // The request to stop reporting it was lost, so repeat it.
        let device = &mut self.session.device;
        if device.press(frame).is_none() || press == Press::Single {
            device.mute_requested = Some(press);
        }
        false
    }

    // A failed write is not repeated: the press then keeps its usual action, and one
    // reported after the recording repeats the request.
    pub(super) async fn sync_mute_press(&mut self, link: &impl crate::microphone::Transport) {
        let press = self.microphone.requested().then(|| self.mute_press());
        if let Some(frame) = self.session.device.report_mute_press(press) {
            let _ = tokio::time::timeout(Duration::from_millis(500), link.transmit(&frame)).await;
        }
    }

    // The link stays up if switching or disconnecting fails. Keep the mode for this link only.
    pub(super) async fn pause_hd(
        &mut self,
        link: &impl crate::microphone::Transport,
        pending: &mut bool,
    ) {
        *pending |= !self.microphone.can_enable();
        self.microphone.pause(link).await;
        // This link may not come around again to give the press back.
        self.sync_mute_press(link).await;
    }

    /// Stop an armed or recording input wherever its link is.
    pub(super) async fn shutdown_hd(&mut self) {
        if let Some(link) = self.microphone.link() {
            self.pause_hd(&link, &mut false).await;
        }
    }

    // Losing stereo removes the source without forgetting a saved choice.
    // Try it again whenever stereo returns on the same connection.
    pub(super) fn due_hd(&mut self, pending: &mut bool) -> Option<Mode> {
        if !self.microphone.can_enable() {
            // A manual start consumes any restore still waiting for an ear report.
            *pending = !self.microphone.offers_setup();
            return None;
        }
        if !*pending {
            return None;
        }
        // A session-only source was already enabled on this link. Restore it
        // immediately so it cannot silently return when a bud is put back in.
        if self.remembered_hd.is_none() {
            *pending = false;
            return self.microphone.session_mode();
        }
        // An app can open the restored input before the AACP handshake settles.
        // A missing report gets a deadline. An explicit zero waits for a bud.
        let worn = self.session.device.worn;
        if worn == Some(0) || (worn.is_none() && self.hd_ear_deadline.is_some()) {
            return None;
        }
        self.hd_ear_deadline = None;
        *pending = false;
        self.remembered_hd
    }
}
