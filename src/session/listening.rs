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
            self.state
                .session
                .report_error("Could not restore listening settings");
        }
    }

    fn mode_available(&self, preset: crate::preferences::Preset) -> bool {
        let device = &self.state.session.device;
        device.settings.contains_key("mode") && device.command("mode", preset.mode).is_some()
    }

    pub(super) async fn apply_preset(
        &mut self,
        preset: crate::preferences::Preset,
        link: Option<&Link>,
        mut startup: Option<&mut Startup>,
    ) -> Result<()> {
        self.state.session.ensure_mode_idle()?;
        ensure!(self.mode_available(preset), "Listening mode unavailable");
        let changes = preset.profile_changes(&self.state.session.device);
        self.send_changes(changes, link, startup.as_deref_mut())
            .await?;
        // A matching profile sends no mode write that would clear the warning.
        self.state
            .session
            .resolve_error("Could not apply listening profile");
        if let Some(startup) = startup {
            // A successful profile also supersedes restores for matching Readings.
            let device = &self.state.session.device;
            startup.deferred.retain(|key, _| {
                !preset.covers(key) || !device.settings.contains_key(key.as_str())
            });
            self.finish_replay(startup);
        }
        Ok(())
    }

    async fn send_changes(
        &mut self,
        changes: Vec<(&'static str, u8)>,
        link: Option<&Link>,
        mut startup: Option<&mut Startup>,
    ) -> Result<()> {
        for (key, value) in changes {
            self.control(key, value, link).await?;
            // A later failure in the batch cannot undo a write already sent.
            if let Some(startup) = startup.as_deref_mut()
                && startup.deferred.remove(key).is_some()
            {
                self.finish_replay(startup);
            }
        }
        Ok(())
    }

    pub(super) fn cancel_blocked_rule(&mut self) {
        if self.trigger.blocked.take().is_some() {
            self.state
                .session
                .resolve_error("Could not apply listening profile");
        }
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
        let newly_assigned = self.trigger.newly_assigned(&self.state.profiles, profiles);
        let rule_changed = self.trigger.rule_changed(&self.state.profiles, profiles);
        self.commit_preferences(next)?;
        // Editing another profile leaves the current app's rule waiting.
        if rule_changed {
            self.cancel_blocked_rule();
        }
        if newly_assigned {
            self.trigger = Default::default();
        }
        Ok(())
    }

    fn new_app_rule(&mut self, app: Option<String>) -> Option<crate::preferences::Preset> {
        let app = self.trigger.change(app)?;
        let rule = self.state.profiles.for_app(app);
        // A different app cancels the previous retry even if it has no rule.
        self.cancel_blocked_rule();
        rule
    }

    pub(super) async fn on_application(
        &mut self,
        app: Option<String>,
        link: Option<&Link>,
        mut startup: Option<&mut Startup>,
    ) {
        let playing = app.is_some();
        let rule = self.new_app_rule(app);
        let first = rule.is_some();
        let Some(preset) = rule.or(self.trigger.blocked.filter(|_| playing)) else {
            return;
        };
        self.trigger.blocked = None;
        let preset = preset.without_pending(&self.state.session.device.pending_edits);
        if self
            .apply_preset(preset, link, startup.as_deref_mut())
            .await
            .is_ok()
        {
            if let Some(startup) = startup {
                self.consume_restore(startup);
            }
        } else {
            self.rule_failed(preset, first);
        }
    }

    fn rule_failed(&mut self, preset: crate::preferences::Preset, first: bool) {
        // Never retry a failed write or a rule that met a pending manual mode.
        let blocked = self.state.session.pending_mode().is_none() && !self.mode_available(preset);
        self.trigger.blocked = blocked.then_some(preset);
        // Leave newer warnings alone while the rule waits. A mode Reading clears
        // the label, so show this one again.
        let newer_warning = !first && !self.state.session.error.is_empty();
        if !(blocked && newer_warning) {
            self.state
                .session
                .report_error("Could not apply listening profile");
        }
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
    async fn failed_profile_batch_preserves_earlier_writes() -> Result<()> {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        app.state.current = Some("demo-0".into());
        app.state.simulate(Model::lookup("A3048").unwrap());
        app.state.demo = false;
        app.state.saved_controls.insert("level".into(), 0);
        let mut startup = Startup {
            deferred: app.state.saved_controls.clone(),
            replaying: true,
            ..app.startup()?
        };
        app.finish_replay(&mut startup);
        // Reject the second write without a Bluetooth socket.
        app.state.session.sent("mode", 3);
        let result = app
            .send_changes(vec![("level", 80), ("mode", 2)], None, Some(&mut startup))
            .await;
        assert_eq!(
            result.unwrap_err().to_string(),
            "Listening mode change in progress"
        );
        assert!(app.restore.controls["demo-0"].0.is_empty());
        app.retry_deferred(&mut startup, None).await;
        assert_eq!(
            app.state.session.device.pending_edits.control("level"),
            Some(80)
        );
        Ok(())
    }
}
