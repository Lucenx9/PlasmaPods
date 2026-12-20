use super::{App, Link, Request};
use anyhow::{Context, Result, ensure};
use plasmapods::audio;
use tokio::time::{Duration, timeout};

impl App<'_> {
    pub(super) async fn restore_listening(&mut self, link: Option<&Link>) {
        let preset = self.prefs.get(self.preference_key().as_deref()).preset;
        let result = if let Some(preset) = preset {
            let changes = preset.reconnect_changes(&self.state.session.device);
            self.send_changes(changes, link).await
        } else {
            self.restore_manual_mode(link).await
        };
        if result.is_err() {
            self.state
                .session
                .report_error("Could not restore listening settings");
        }
    }

    pub(super) async fn apply_preset(
        &mut self,
        preset: crate::preferences::Preset,
        link: Option<&Link>,
        explicit: bool,
    ) -> Result<()> {
        let session = &self.state.session;
        session.ensure_mode_idle()?;
        ensure!(
            session.device.settings.contains_key("mode")
                && session.device.command("mode", preset.mode).is_some(),
            "Listening mode unavailable"
        );
        let mut changes = preset.profile_changes(&session.device);
        if !explicit {
            changes.retain(|(key, _)| session.device.pending_edits.control(key).is_none());
        }
        self.send_changes(changes, link).await
    }

    async fn send_changes(
        &mut self,
        changes: Vec<(&'static str, u8)>,
        link: Option<&Link>,
    ) -> Result<()> {
        for (key, value) in changes {
            self.control(key, value, link).await?;
        }
        Ok(())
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
        self.commit_preferences(next)?;
        if newly_assigned {
            self.trigger = Default::default();
        }
        Ok(())
    }

    pub(super) async fn on_application(
        &mut self,
        app: Option<String>,
        link: Option<&Link>,
        startup: Option<&mut super::Startup>,
    ) {
        let Some(preset) = self
            .trigger
            .change(app)
            .and_then(|app| self.state.profiles.for_app(app))
        else {
            return;
        };
        if self.apply_preset(preset, link, false).await.is_ok() {
            if let Some(startup) = startup {
                self.consume_restore(startup);
            }
        } else {
            self.state
                .session
                .report_error("Could not apply listening profile");
        }
    }
}
