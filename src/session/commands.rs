use super::{App, Link, Request, Startup, State};
use anyhow::{Context, Result, ensure};

impl State {
    // A second click can wait in the queue until the first one has connected the pair.
    pub(super) fn already_connected(&self, req: &Request) -> bool {
        match (req.key.as_str(), self.session.status) {
            ("connect", "sync" | "unavailable" | "ready") => true,
            ("select", "ready") => self.current == req.text,
            _ => false,
        }
    }
}

impl App<'_> {
    pub(super) fn check_target(&self, req: &Request) -> Result<()> {
        ensure!(req.is_for(self.state.current.as_deref()), "Device changed");
        Ok(())
    }

    async fn select(&mut self, req: &Request) -> Result<()> {
        let pair = self.pair(req.text.as_deref())?;
        let id = pair.id.clone();
        if pair.connect(true).await? {
            // The catalog can miss that an inactive pair left and came back.
            self.restore.rearm(&id);
        }
        self.preferred = Some(id);
        self.restore.refreshing = None;
        Ok(())
    }

    pub(super) async fn idle(&mut self, req: Request) -> Result<bool> {
        if req.reply.is_closed() {
            return Ok(false);
        }
        let result = self.idle_request(&req).await;
        let done = result.is_ok().then_some(req.key.as_str());
        let retry = matches!(done, Some("refresh" | "select"));
        let quit = matches!(done, Some("select" | "disconnect"));
        self.finish_request(req, result, quit)?;
        Ok(retry)
    }

    pub(super) async fn idle_request(&mut self, req: &Request) -> Result<()> {
        self.check_target(req)?;
        if self.state.already_connected(req) {
            return Ok(());
        }
        match req.key.as_str() {
            "history" | "clearHistory" | "eraseAllHistory" => self.history_command(req),
            "forgetPair" | "retryKeys" => self.erase_pair(req, None).await,
            "forget" => self.forget(req.text.as_deref()),
            "select" => self.select(req).await,
            "disconnect" if matches!(self.state.session.status, "sync" | "unavailable") => {
                let device = self
                    .pair(req.target.as_deref())?
                    .device
                    .clone()
                    .context("Device unavailable")?;
                self.disconnect(&device).await
            }
            "connect" if self.state.session.status == "offline" => self
                .pair(req.target.as_deref())?
                .connect(true)
                .await
                .map(drop),
            "language" | "indicator" | "setup" => self.preference(&req.key, req.value),
            "refresh" => Ok(()),
            _ => Err(anyhow::anyhow!("AirPods disconnected")),
        }
    }

    pub(super) async fn request(
        &mut self,
        mut req: Request,
        link: Option<&Link>,
        startup: &mut Startup,
    ) -> Result<bool> {
        if req.reply.is_closed() {
            return Ok(false);
        }
        self.resolve_shortcut(&mut req);
        let result = self.link_request(&req, link, Some(startup)).await;
        let quit = matches!(result, Ok(true));
        // A rejected, stale, or unrelated request must not cancel the active pair's restore.
        if result.is_ok() {
            self.after_request(&req, quit, startup).await;
        } else {
            self.schedule_restore(startup);
        }
        self.finish_request(req, result.map(|_| ()), quit)
    }

    pub(super) fn finish_request(
        &mut self,
        req: Request,
        result: Result<()>,
        quit: bool,
    ) -> Result<bool> {
        if quit {
            self.reset("starting");
        }
        // A failed command can still change the state. Its consent may be saved, for example.
        self.publish()?;
        let _ = req.reply.send(result.map(|()| self.state.revision));
        Ok(quit)
    }

    pub(super) async fn link_request(
        &mut self,
        req: &Request,
        link: Option<&Link>,
        startup: Option<&mut Startup>,
    ) -> Result<bool> {
        self.check_target(req)?;
        if req.key == "refreshOne" {
            // Return to the catalog without asking BlueZ to disconnect the pair.
            ensure!(req.value == 1 && self.can_refresh(), "Command unavailable");
            self.restore.refreshing.clone_from(&req.target);
            return Ok(true);
        }
        if self.state.already_connected(req) {
            return Ok(false);
        }
        if req.key == "select" {
            self.pair(req.text.as_deref())?;
            if let (Some(link), Some(startup)) = (link, startup) {
                self.state.pause_hd(link, &mut startup.restore_hd).await;
            }
            self.select(req).await?;
            return Ok(true);
        }
        self.apply(req, link, startup).await?;
        if self.state.profiles.automated() && req.is_listening() {
            self.cancel_rule();
            self.pair_restore().trigger.manual();
        }
        Ok(req.key == "disconnect")
    }

    pub(super) async fn apply(
        &mut self,
        req: &Request,
        link: Option<&Link>,
        startup: Option<&mut Startup>,
    ) -> Result<()> {
        if matches!(
            req.key.as_str(),
            "history" | "clearHistory" | "eraseAllHistory"
        ) {
            return self.history_command(req);
        }
        ensure!(
            self.state.session.status == "ready"
                || matches!(req.key.as_str(), "disconnect" | "setup"),
            "Controls unavailable"
        );
        match (req.key.as_str(), link) {
            ("microphone", _) => self.choose_microphone_side(req.value, link).await,
            ("hdMicKeepOn", _) => self.keep_microphone_on(req.value),
            ("hdMicDefault", _) => self.default_input(req.value),
            ("hdMicDictation", _) => self.dictation(req.value),
            ("hdMic" | "hdMicStereo" | "hdMicMute" | "sessionHD" | "rememberHD", _) => {
                self.hd_request(req, link).await
            }
            ("profileApply", _) => {
                self.apply_preset(self.state.profiles.get(req.value)?, link)
                    .await
            }
            ("profileSave" | "profileDelete" | "profileRule" | "profileDetect", _) => {
                self.edit_profile(req, link).await
            }
            ("forgetPair" | "retryKeys", _) => self.erase_pair(req, link).await,
            ("forget", _) => self.forget(req.text.as_deref()),
            ("proximity", _) if req.value == 0 => self.forget(req.target.as_deref()),
            ("proximity", Some(link)) => {
                self.check_proximity(req.value)?;
                // This task reads the response only after the preference is committed and published.
                link.send(crate::proximity::REQUEST)
                    .await
                    .context("Could not request proximity keys")?;
                self.pair_restore().keys_failed = false;
                self.preference(&req.key, req.value)
            }
            (
                "pause" | "popup" | "alerts" | "osd" | "exportBattery" | "proximity"
                | "autoConnect" | "lidPopup" | "pauseLast" | "duckMode" | "duckResume" | "restore"
                | "language" | "resume" | "duck" | "indicator" | "setup",
                _,
            ) => self.preference(&req.key, req.value),
            ("disconnect", Some(link)) => {
                if let Some(startup) = startup {
                    self.state.pause_hd(link, &mut startup.restore_hd).await;
                }
                self.disconnect(&link.device).await
            }
            (key @ ("volume" | "mute" | "output"), audio) => match audio {
                Some(link) => self.change_audio(req, link).await,
                None => self.state.demo_audio(key, req.value),
            },
            ("rename", _) => {
                self.rename(req.text.as_deref().context("Invalid value")?, link)
                    .await
            }
            _ => match req.remembered_control() {
                Some(key) => self.choose_control(key, req.value, link).await,
                None => self.control(&req.key, req.value, link).await,
            },
        }
    }

    async fn rename(&mut self, name: &str, link: Option<&Link>) -> Result<()> {
        let packet = self
            .state
            .session
            .device
            .rename(name)
            .context("Invalid AirPods name")?;
        if let Some(link) = link {
            return link.send(&packet).await.context("Could not send command");
        }
        self.state.name = name.to_owned();
        if let Some(pair) = self
            .state
            .pairs
            .iter_mut()
            .find(|p| Some(&p.id) == self.state.current.as_ref())
        {
            pair.name = name.to_owned();
        }
        Ok(())
    }

    pub(super) async fn control(
        &mut self,
        key: &str,
        value: u8,
        link: Option<&Link>,
    ) -> Result<()> {
        self.send_control(key, value, async |frame| {
            if let Some(link) = link {
                link.send(frame).await?;
            }
            Ok(())
        })
        .await?;
        // Profiles and reconnects can also turn detection off without a reply.
        if key == "conversation" && value == 0 {
            self.restore_volume().await;
        }
        Ok(())
    }

    /// Returns whether nothing needs a write: the AirPods already use this value or,
    /// for the listening mode, it is already sent.
    /// Many AirPods never answer a change. Writing the value they already reported
    /// would leave a confirmed setting unconfirmed.
    fn keep_current(&mut self, key: &str, value: u8) -> bool {
        if key != "mode" {
            let confirmed = self.state.session.device.confirmed(key, value);
            if confirmed {
                self.pair_restore().waiting.remove(key);
            }
            return confirmed;
        }
        if self.state.session.needs_mode(value) {
            return false;
        }
        // Only choosing the current Reading supersedes an expired save.
        if self.state.session.pending_mode().is_none() {
            self.pair_restore().save_pending_mode = None;
        }
        self.state.session.keep_mode();
        true
    }

    pub(super) async fn send_control(
        &mut self,
        key: &str,
        value: u8,
        send: impl AsyncFnOnce(&[u8]) -> Result<()>,
    ) -> Result<()> {
        let frame = self
            .state
            .session
            .device
            .command(key, value)
            .context("Command unavailable")?;
        if self.keep_current(key, value) {
            return Ok(());
        }
        if key == "mode" {
            self.state.session.ensure_mode_idle()?;
        }
        send(&frame).await.context("Could not send command")?;
        let restore = self.pair_restore();
        if key == "mode" {
            restore.save_pending_mode = None;
        }
        // Any write that goes out replaces a saved choice still waiting to be restored.
        restore.waiting.remove(key);
        if key == "stem" {
            restore.stem = value == 1;
        }
        if !self.state.demo || key == "stem" {
            self.state.session.sent(key, value);
            self.schedule_readback(key);
        } else {
            self.state.session.report(&frame);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        Model,
        lifecycle::{app, private_bus, ready_pair, request},
    };

    #[tokio::test]
    async fn a_repeated_connect_succeeds_once_the_pair_is_connected() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        // The second click waits in the queue while BlueZ connects.
        let (mut connect, _reply) = request("connect", 1);
        connect.target = Some(pair.id);
        for status in ["sync", "unavailable"] {
            app.state.session.status = status;
            assert!(app.idle_request(&connect).await.is_ok(), "{status}");
        }
        for status in ["sync", "ready"] {
            app.state.session.status = status;
            let quit = app.link_request(&connect, None, None).await;
            assert!(matches!(quit, Ok(false)), "{status}");
        }
        connect.target = Some("other".into());
        assert!(app.idle_request(&connect).await.is_err());
    }

    #[tokio::test]
    async fn the_setup_answer_survives_a_pair_switch() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        // The widget still names the pair it showed before the switch.
        let (mut answer, _reply) = request("setup", 0);
        answer.target = Some("previous".into());
        for status in ["sync", "ready"] {
            app.state.session.status = status;
            app.prefs.setup = true;
            let quit = app.link_request(&answer, None, None).await;
            assert!(matches!(quit, Ok(false)), "{status}: {quit:?}");
            assert!(!app.prefs.setup, "{status}");
        }
        app.prefs.setup = true;
        assert!(app.idle_request(&answer).await.is_ok());
        assert!(!app.prefs.setup);
        answer.key = "pause".into();
        assert!(app.link_request(&answer, None, None).await.is_err());
    }
}
