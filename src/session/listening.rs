use super::{App, Link, Request, Startup};
use anyhow::{Context, Result, ensure};
use plasmapods::audio;
use tokio::time::{Duration, timeout};

impl App<'_> {
    // A failed write leaves the saved mode to the next report or AACP session,
    // like the other saved controls.
    pub(super) async fn restore_listening(&mut self, startup: &mut Startup, link: Option<&Link>) {
        startup.restore_at = None;
        let Some(mode) = self.restore_mode() else {
            return;
        };
        if self.control("mode", mode, link).await.is_ok() {
            self.consume_restore(startup);
        } else {
            self.pair_restore().mode_unsent = true;
        }
    }

    pub(super) fn mode_available(&self, mode: u8) -> bool {
        let device = &self.state.session.device;
        device.settings.contains_key("mode") && device.command("mode", mode).is_some()
    }

    pub(super) async fn apply_preset(
        &mut self,
        preset: crate::preferences::Preset,
        link: Option<&Link>,
    ) -> Result<()> {
        self.state.session.ensure_mode_idle()?;
        ensure!(
            self.mode_available(preset.mode),
            "Listening mode unavailable"
        );
        let changes = preset.profile_changes(&self.state.session.device);
        for (key, value) in changes {
            self.control(key, value, link).await?;
        }
        // A matching mode skips control() but still supersedes the previous mode warning.
        self.state.session.keep_mode();
        // A successful profile also supersedes restores for matching Readings.
        let settings = &self.state.session.device.settings;
        self.restore
            .pair(self.state.current.as_deref())
            .waiting
            .retain(|key, _| !preset.covers(key) || !settings.contains_key(key.as_str()));
        Ok(())
    }

    // A failed rule is not retried, but its settings can still be chosen on the AirPods.
    pub(super) fn settle_rule(&mut self) {
        let Some(preset) = self.pair_restore().trigger.failed else {
            return;
        };
        let session = &self.state.session;
        // `profile_changes` ignores a mode that is unavailable or still pending.
        if !self.mode_available(preset.mode) || session.pending_mode().is_some() {
            return;
        }
        // After a control retry the mode can arrive before the other Readings.
        let reported = preset.controls().all(|(key, _)| {
            !session.device.supports(&key) || session.device.settings.contains_key(key.as_str())
        });
        if reported && preset.profile_changes(&session.device).is_empty() {
            self.pair_restore().trigger.failed = None;
        }
    }

    pub(super) fn cancel_rule(&mut self) {
        let trigger = &mut self.pair_restore().trigger;
        trigger.blocked = None;
        trigger.failed = None;
    }

    pub(super) async fn edit_profile(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        let address = self.preference_key().context("Device unavailable")?;
        let mut next = self.prefs.clone();
        let profiles = next.profiles.entry(address).or_default();
        match req.key.as_str() {
            "profileSave" => profiles.save(req.value, &self.state.session)?,
            "profileDetect" => {
                let app = if let Some(link) = link {
                    timeout(
                        Duration::from_secs(2),
                        audio::active_app(self.bus, link.device.address()),
                    )
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .context("Play audio from a single app on these AirPods")?
                } else {
                    "org.example.Music".to_owned()
                };
                profiles.bind(&format!("{}:{app}", req.value))?;
            }
            "profileDelete" => profiles.remove(req.value)?,
            "profileRule" => profiles.bind(req.text.as_deref().context("Invalid value")?)?,
            _ => anyhow::bail!("Command unavailable"),
        }
        let start_polling = !self.state.profiles.automated() && profiles.automated();
        let trigger = &self.restore.pair(self.state.current.as_deref()).trigger;
        let newly_assigned = trigger.newly_assigned(&self.state.profiles, profiles);
        let rule_changed = trigger.rule_changed(&self.state.profiles, profiles);
        self.commit_preferences(next)?;
        // Without rules we stopped observing apps. The first poll cannot prove a switch.
        if start_polling {
            self.pair_restore().trigger = Default::default();
        } else if rule_changed {
            self.cancel_rule();
        }
        self.pair_restore().trigger.new_links = newly_assigned;
        Ok(())
    }

    fn new_app_rule(&mut self, app: Option<String>) -> Option<crate::preferences::Preset> {
        let trigger = &mut self.restore.pair(self.state.current.as_deref()).trigger;
        let app = trigger.change(app)?;
        let rule = self.state.profiles.for_app(app);
        // A different app cancels the previous retry even if it has no rule.
        self.cancel_rule();
        rule
    }

    pub(super) async fn on_application(
        &mut self,
        app: Option<String>,
        link: Option<&Link>,
        startup: Option<&mut Startup>,
    ) {
        let playing = app.is_some();
        let rule = self.new_app_rule(app);
        let trigger = &mut self.pair_restore().trigger;
        let Some(preset) = rule.or(trigger.blocked.filter(|_| playing)) else {
            return;
        };
        trigger.blocked = None;
        // App rules leave manual edits alone for both writes and matching Readings.
        let edits = &self.state.session.device.pending_edits;
        let preset = preset.filter_optional_controls(|key| edits.control(key).is_none());
        if self.apply_preset(preset, link).await.is_ok() {
            if let Some(startup) = startup {
                self.consume_restore(startup);
            }
        } else {
            self.rule_failed(preset);
        }
    }

    fn rule_failed(&mut self, preset: crate::preferences::Preset) {
        // Never retry a failed write or a rule that met a pending manual mode.
        let blocked =
            self.state.session.pending_mode().is_none() && !self.mode_available(preset.mode);
        // A blocked rule can still apply controls whose first Reading arrives later.
        let settings = &self.state.session.device.settings;
        let failed =
            (!blocked).then(|| preset.filter_optional_controls(|key| settings.contains_key(key)));
        let trigger = &mut self.pair_restore().trigger;
        trigger.blocked = blocked.then_some(preset);
        trigger.failed = failed;
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        Model, Startup,
        lifecycle::{app, private_bus},
    };
    use anyhow::Result;

    #[tokio::test]
    async fn a_rejected_mode_change_preserves_an_earlier_manual_level() -> Result<()> {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        app.state.current = Some("demo-0".into());
        app.state.simulate(Model::lookup("A3048").unwrap());
        app.state.demo = false;
        app.state.saved_controls.insert("level".into(), 0);
        let restore = app.pair_restore();
        restore.replayed = true;
        restore.waiting = [("level".into(), 0)].into();
        app.state.session.sent("mode", 3);
        app.control("level", 80, None).await?;
        let result = app.control("mode", 2, None).await;
        assert_eq!(
            result.unwrap_err().to_string(),
            "Listening mode change in progress"
        );
        assert!(app.pair_restore().waiting.is_empty());
        app.retry_waiting(&mut Startup::default(), None).await;
        assert_eq!(
            app.state.session.device.pending_edits.control("level"),
            Some(80)
        );
        Ok(())
    }
}
