use super::{App, Link, Request};
use anyhow::{Context, Result, ensure};
use plasmapods::Warning;

impl App<'_> {
    pub(super) fn forget(&mut self, id: Option<&str>) -> Result<()> {
        let pair = self.pair(id)?;
        let key = pair.preference_key();
        let pair_id = pair.id.clone();
        ensure!(self.prefs.get(Some(&key)).proximity, "Command unavailable");
        let mut next = self.prefs.clone();
        next.update(Some(key.clone()), "proximity", 0)?;
        if let Some(device) = &pair.device {
            next.pending_key_removals.insert(key);
            next.save().context("Could not save settings")?;
            self.nearby.forget(device.address(), self.state.language);
        }
        self.nearby.clear(&pair_id);
        self.prefs = next;
        self.apply_preferences();
        Ok(())
    }

    pub(super) async fn erase_pair(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        let id = req.text.as_deref().context("Device unavailable")?;
        let pair = self.pair(Some(id))?;
        let current = self.state.current.as_deref() == Some(id);
        ensure!(
            current || (self.state.current.is_none() && self.state.session.status == "multiple"),
            "Device changed"
        );
        let key = pair.preference_key();
        let address = pair.device.as_ref().map(bluer::Device::address);
        if req.key == "retryKeys" {
            let addr = address.context("Device unavailable")?;
            ensure!(
                !self.prefs.get(Some(&key)).proximity && self.nearby.removal_failed(addr),
                "Command unavailable"
            );
            self.nearby.forget(addr, self.state.language);
            return Ok(());
        }
        ensure!(req.key == "forgetPair", "Command unavailable");
        let next = self
            .prefs
            .without_pair(&key, self.state.demo)
            .context("Could not save settings")?;
        self.commit_preferences(next)?;
        if let Some(pair) = self.restore.pairs.get_mut(id) {
            pair.waiting.clear();
            pair.stem = false;
        }
        if let Some(addr) = address {
            self.nearby.forget(addr, self.state.language);
        }
        self.nearby.clear(id);
        if current {
            self.clear_session_choices(link).await;
        }
        self.history.clear(&key, self.state.demo)
    }

    async fn clear_session_choices(&mut self, link: Option<&Link>) {
        self.pair_restore().save_pending_mode = None;
        self.state.session.clear_save_errors();
        self.state.session.resolve(Warning::ModeRestore);
        self.resolve_replay_warning();
        // Forget leaves the link open. Ignore further stem events until a new opt-in.
        self.state.session.device.stem = false;
        self.cancel_rule();
        self.trigger = Default::default();
        self.playback.cancel_resume();
        self.restore_volume().await;
        if let Some(link) = link {
            self.state.microphone.stop(link).await;
        } else if self.state.demo {
            let _ = self
                .state
                .microphone
                .set(crate::microphone::Request::Off, None)
                .await;
        }
    }
}
