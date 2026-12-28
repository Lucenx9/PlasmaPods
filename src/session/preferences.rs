use super::{App, Preferences, Request};
use anyhow::{Context, Result, ensure};

impl App<'_> {
    pub(super) fn apply_preferences(&mut self) {
        let prefs = self.prefs.get(self.preference_key().as_deref());
        self.state.session.pause = prefs.pause;
        self.state.resume = prefs.resume;
        self.state.duck = prefs.duck;
        self.state.history_enabled = prefs.history && self.state.current.is_some();
        self.apply_notifications(&prefs);
        self.state.restore = prefs.preset.is_some();
        self.state.remembered_hd = prefs.remembered_hd;
        self.state.hd_offer_standby = prefs.hd_keep_on.is_none()
            && prefs.remembered_hd.is_none()
            && self.prefs.ensure_loaded().is_ok();
        self.state
            .microphone
            .keep_on(prefs.hd_keep_on.unwrap_or(false));
        self.state.microphone.default_input = prefs.hd_default;
        self.state.microphone.dictation = prefs.hd_dictation;
        self.apply_saved_controls(prefs.microphone_side);
        self.state.profiles = self
            .preference_key()
            .and_then(|id| self.prefs.profiles.get(&id).cloned())
            .unwrap_or_default();
        self.state.osd = prefs.osd;
        self.state.proximity = prefs.proximity;
        self.state.lid_popup = prefs.proximity && prefs.lid_popup;
        self.state.pause_last = prefs.pause_last;
        self.state.duck_mode = prefs.duck_mode;
        self.state.duck_resume = prefs.duck_resume;
        self.state.auto_connect = prefs.proximity && prefs.auto_connect;
        self.state.export_battery = prefs.export_battery;
        self.state.language = self.prefs.language;
        self.state.indicator = self.prefs.indicator;
        self.state.setup = self.prefs.setup;
        if !self.state.resume {
            self.playback.cancel_resume()
        }
    }

    fn apply_notifications(&mut self, prefs: &crate::preferences::DevicePrefs) {
        self.state.popup = prefs.popup;
        if !prefs.popup {
            self.state.connected_at = None;
            let pair = self.pair_restore();
            pair.unannounced = false;
            pair.connection_notice.abort_all();
        }
        self.state.session.alerts = prefs.alerts;
        // Low battery alerts start over once they are turned on again.
        if !prefs.alerts {
            self.pair_restore().alerts = Default::default();
        }
    }

    pub(super) fn record_battery(&mut self) -> Result<()> {
        if self.state.history_enabled {
            let key = self.preference_key().context("Device unavailable")?;
            self.history
                .record(&key, &self.state.session.device, self.state.demo)?;
        }
        Ok(())
    }

    pub(super) fn history_command(&mut self, req: &Request) -> Result<()> {
        if req.key == "eraseAllHistory" && req.value == 1 {
            let mut next = self.prefs.clone();
            next.disable_history();
            self.commit_preferences(next)?;
            return self.history.erase_all(self.state.demo);
        }
        let key = self.preference_key().context("Device unavailable")?;
        match (req.key.as_str(), req.value, self.state.session.status) {
            ("clearHistory", 1, _) => self.history.clear(&key, self.state.demo),
            ("history", 0, _) => {
                self.preference("history", 0)?;
                self.history.clear(&key, self.state.demo)
            }
            ("history", 1, "ready") if self.state.history_enabled => Ok(()),
            ("history", 1, "ready") => {
                // A failed save must leave existing readings intact.
                self.preference("history", 1)?;
                if let Err(error) = self.history.clear(&key, self.state.demo) {
                    // Otherwise a restart could show readings from before this opt-in.
                    self.preference("history", 0)?;
                    return Err(error);
                }
                // Cached levels can populate the chart but aren't a new report.
                let levels = self.state.session.device.levels;
                // If this fails, the opt-in is still saved and the next report writes again.
                let _ = self.history.snapshot(&key, levels, self.state.demo);
                Ok(())
            }
            _ => anyhow::bail!("Invalid value"),
        }
    }

    pub(super) fn check_proximity(&self, value: u8) -> Result<()> {
        let device = &self.state.session.device;
        ensure!(
            value == 1 && device.model.is_some() && !device.headphones,
            "Command unavailable"
        );
        Ok(())
    }

    pub(super) fn preference(&mut self, key: &str, v: u8) -> Result<()> {
        if key == "proximity" {
            self.check_proximity(v)?;
        }
        if matches!(key, "duck" | "duckMode" | "duckResume") {
            ensure!(
                self.state.session.device.supports("conversation"),
                "Command unavailable"
            );
        }
        let mut next = self.prefs.clone();
        if key == "restore" {
            let address = self.preference_key().context("Device unavailable")?;
            let preset = match v {
                0 => None,
                1 => Some(crate::preferences::Preset::capture(&self.state.session)?),
                _ => anyhow::bail!("Invalid value"),
            };
            next.set_preset(address, preset);
        } else {
            next.update(self.preference_key(), key, v)?;
        }
        self.commit_preferences(next)
    }

    pub(super) fn commit_preferences(&mut self, mut next: Preferences) -> Result<()> {
        self.save_preferences(&mut next)?;
        self.prefs = next;
        self.apply_preferences();
        Ok(())
    }
    pub(super) fn save_preferences(&self, next: &mut Preferences) -> Result<()> {
        if !self.state.demo {
            next.save().context("Could not save settings")?
        }
        Ok(())
    }
}
