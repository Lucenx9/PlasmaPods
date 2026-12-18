use super::{App, Link, Request};
use crate::microphone::{Mode, Request as HdRequest};
use anyhow::{Context, Result, ensure};

impl App<'_> {
    pub(super) async fn choose_microphone_side(
        &mut self,
        side: u8,
        link: Option<&Link>,
    ) -> Result<()> {
        let address = self.preference_key().context("Device unavailable")?;
        self.control("microphone", side, link).await?;
        if self.state.microphone_side == Some(side) {
            return Ok(());
        }
        let mut next = self.prefs.clone();
        next.set_microphone_side(address, side);
        self.commit_preferences(next)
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
        if self.control("microphone", side, link).await.is_err() {
            self.state.session.error = "Could not send command".into();
            return false;
        }
        true
    }

    pub(super) async fn restore_hd(&mut self, link: &Link, pending: &mut bool) -> Result<()> {
        if let Some(mode) = self.state.due_hd(pending) {
            self.state
                .microphone
                .set(HdRequest::Session(mode), Some(link))
                .await?;
        }
        Ok(())
    }

    pub(super) fn remember_hd(&mut self, mode: Option<Mode>) -> Result<()> {
        if mode == self.state.remembered_hd {
            return Ok(());
        }
        let address = self.preference_key().context("Device unavailable")?;
        let mut next = self.prefs.clone();
        next.remember_hd(address, mode);
        if mode.is_some() {
            return self.commit_preferences(next);
        }
        // An opt-out holds for this connection even if it cannot be saved.
        let saved = self.save_preferences(&next);
        self.prefs = next;
        self.apply_preferences();
        saved
    }

    pub(super) async fn hd_request(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        let request = match (req.key.as_str(), req.value) {
            ("hdMic", 0) if self.state.remembered_hd.is_some() => {
                // Always shut down capture, even if saving the opt-out fails.
                self.state
                    .microphone
                    .stop(link.context("Device unavailable")?)
                    .await;
                return self.remember_hd(None);
            }
            ("hdMic", 0) => HdRequest::Off,
            // Older clients only granted permission for one call.
            ("hdMic", 1) => HdRequest::Enable,
            ("hdMicStereo", 1) if link.is_some() => HdRequest::KeepStereo,
            ("sessionHD" | "rememberHD", value) if link.is_some() => {
                ensure!(self.state.microphone.can_enable(), "Command unavailable");
                let mode = Mode::from_value(value)?;
                self.remember_hd((req.key == "rememberHD").then_some(mode))?;
                HdRequest::Session(mode)
            }
            _ => anyhow::bail!("Command unavailable"),
        };
        self.state.microphone.set(request, link).await
    }
}

impl super::State {
    // Losing stereo removes the source without forgetting a saved choice.
    // Try it again whenever stereo returns on the same connection.
    pub(super) fn due_hd(&self, pending: &mut bool) -> Option<Mode> {
        if !self.microphone.offered() {
            *pending = true;
        }
        if !(*pending && self.microphone.can_enable()) {
            return None;
        }
        *pending = false;
        self.remembered_hd
    }
}
