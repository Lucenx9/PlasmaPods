use super::{App, Link, Request, Startup};
use crate::preferences::Controls;
use anyhow::{Context, Result};

impl Request {
    // Existing Set and SetFor integrations keep their session-only commands.
    pub(super) fn remembered_control(&self) -> Option<&str> {
        self.key
            .strip_prefix("remember.")
            .filter(|key| *key != "microphone")
    }

    pub(super) fn control_key(&self) -> &str {
        self.remembered_control().unwrap_or(&self.key)
    }
}

impl App<'_> {
    pub(super) async fn choose_control(
        &mut self,
        key: &str,
        value: u8,
        link: Option<&Link>,
    ) -> Result<()> {
        self.control(key, value, link).await?;
        if key == "mode" && self.state.session.pending.is_some() {
            self.state.save_pending_mode = true;
            return Ok(());
        }
        self.remember_control(key, value)
    }

    fn remember_control(&mut self, key: &str, value: u8) -> Result<()> {
        let address = self.preference_key().context("Device unavailable")?;
        let preset = self.prefs.get(Some(&address)).preset;
        if preset.is_some_and(|snapshot| snapshot.covers(key))
            || self.state.saved_controls.get(key) == Some(&value)
        {
            return Ok(());
        }
        let mut next = self.prefs.clone();
        next.remember_control(address, key, value);
        self.commit_preferences(next)
    }

    pub(super) fn confirm_manual_mode(&mut self, pending: Option<u8>) {
        let Some(mode) = pending else { return };
        if self.state.session.pending.is_some()
            || !std::mem::take(&mut self.state.save_pending_mode)
        {
            return;
        }
        if self.state.session.device.settings.get("mode") == Some(&mode)
            && self.remember_control("mode", mode).is_err()
        {
            self.state.session.error = "Could not save settings".into();
        }
    }

    pub(super) fn schedule_restore(&self, startup: &mut Startup) {
        use tokio::time::{Duration, Instant};
        if !startup.allow_restore || self.state.session.device.model.is_none() {
            return;
        }
        // Late reports can unlock the saved mode. Start the settling interval once
        // it is available and cancel it again if a prerequisite disappears.
        if self.state.restore || self.manual_mode().is_some() {
            startup
                .restore_at
                .get_or_insert_with(|| Instant::now() + Duration::from_secs(1));
        } else {
            startup.restore_at = None;
        }
    }

    fn manual_mode(&self) -> Option<u8> {
        let device = &self.state.session.device;
        let mode = *self.state.saved_controls.get("mode")?;
        device.settings.get("mode")?;
        device.command("mode", mode)?;
        Some(mode)
    }

    pub(super) async fn restore_manual_mode(&mut self, link: Option<&Link>) -> Result<()> {
        if let Some(mode) = self.manual_mode() {
            self.control("mode", mode, link).await?;
        }
        Ok(())
    }

    pub(super) async fn restore_controls(&mut self, link: Option<&Link>) -> Controls {
        let mut choices = self.state.saved_controls.clone();
        // Mode waits for initial readings and yields to a pinned listening snapshot.
        choices.remove("mode");
        self.replay_controls(choices, link).await
    }

    pub(super) fn cancel_deferred(&self, startup: &mut Startup, key: &str) {
        startup.deferred.remove(key);
        if key == "allowOff" {
            startup.deferred.remove("cycle");
        }
    }

    pub(super) async fn retry_deferred(&mut self, startup: &mut Startup, link: &Link) {
        let choices = std::mem::take(&mut startup.deferred);
        startup.deferred = self.replay_controls(choices, Some(link)).await;
    }

    fn can_defer(&self, key: &str, value: u8) -> bool {
        match key {
            "optimized" => true,
            "cycle" if value & !self.state.session.device.cycle_mask() == 1 => {
                let device = &self.state.session.device;
                device.supports("allowOff")
                    && self.state.saved_controls.get("allowOff") != Some(&0)
                    && (device.settings.get("allowOff") != Some(&0)
                        || device.sent.get("allowOff") == Some(&1))
            }
            _ => false,
        }
    }

    fn defer_control(&self, deferred: &mut Controls, key: String, value: u8) {
        if self.can_defer(&key, value) {
            deferred.insert(key, value);
        }
    }

    pub(super) async fn replay_controls(
        &mut self,
        choices: Controls,
        link: Option<&Link>,
    ) -> Controls {
        let mut deferred = Controls::new();
        // Sorted keys apply allowOff before cycle. Only a report can unlock Off or optimized.
        for (key, value) in choices {
            let device = &self.state.session.device;
            if !device.supports(&key) || device.settings.get(key.as_str()) == Some(&value) {
                continue;
            }
            if device.command(&key, value).is_none() {
                self.defer_control(&mut deferred, key, value);
                continue;
            }
            if self.control(&key, value, link).await.is_err() {
                self.state.session.error = "Could not send command".into();
            }
        }
        deferred
    }
}
