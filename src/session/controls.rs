use super::{App, Link, Startup};
use crate::preferences::Controls;
use anyhow::{Context, Result};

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

    pub(super) async fn restore_manual_mode(&mut self, link: Option<&Link>) -> Result<()> {
        let device = &self.state.session.device;
        let Some(&mode) = self.state.saved_controls.get("mode") else {
            return Ok(());
        };
        if device.settings.contains_key("mode") && device.command("mode", mode).is_some() {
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

    pub(super) async fn retry_deferred(&mut self, startup: &mut Startup, link: &Link) {
        let choices = std::mem::take(&mut startup.deferred);
        startup.deferred = self.replay_controls(choices, Some(link)).await;
    }

    async fn replay_controls(&mut self, choices: Controls, link: Option<&Link>) -> Controls {
        let mut deferred = Controls::new();
        // Sorted keys apply allowOff before cycle. Only a report can unlock Off or optimized.
        for (key, value) in choices {
            let device = &self.state.session.device;
            if !device.supports(&key) || device.settings.get(key.as_str()) == Some(&value) {
                continue;
            }
            if device.command(&key, value).is_none() {
                deferred.insert(key, value);
                continue;
            }
            if self.control(&key, value, link).await.is_err() {
                self.state.session.error = "Could not send command".into();
            }
        }
        deferred
    }
}
