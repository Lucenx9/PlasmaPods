use super::{App, Link, Pair, Request, Startup, State};
use anyhow::{Context, Result, ensure};
use std::collections::VecDeque;
use tokio::sync::mpsc;

// Keep device commands in arrival order across a connection attempt, even if a
// BlueZ restart cancels the attempt and a different session loop takes over.
pub(super) struct Requests {
    incoming: mpsc::Receiver<Request>,
    deferred: VecDeque<Request>,
}

impl From<mpsc::Receiver<Request>> for Requests {
    fn from(incoming: mpsc::Receiver<Request>) -> Self {
        Self {
            incoming,
            deferred: VecDeque::new(),
        }
    }
}

impl Requests {
    pub(super) async fn recv(&mut self) -> Option<Request> {
        let mut req = match self.deferred.pop_front() {
            Some(req) => req,
            None => self.incoming.recv().await?,
        };
        req.queue_slot.take();
        Some(req)
    }

    async fn preference(&mut self) -> Option<Request> {
        while let Some(mut req) = self.incoming.recv().await {
            if req.global_preference() {
                req.queue_slot.take();
                return Some(req);
            }
            self.deferred.push_back(req);
        }
        None
    }
}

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

    // These commands work even before the AirPods are ready. History still belongs to the pair.
    pub(super) fn local_command(&mut self, req: &Request) -> Option<Result<()>> {
        match req.key.as_str() {
            "history" | "clearHistory" | "eraseAllHistory" => Some(self.history_command(req)),
            _ if req.global_preference() => Some(self.preference(&req.key, req.value)),
            _ => None,
        }
    }

    async fn connect(&mut self, pair: &Pair) -> Result<bool> {
        let connecting = pair.connect(true);
        tokio::pin!(connecting);
        loop {
            tokio::select! {
                biased;
                result = &mut connecting => return result,
                Some(req) = self.rx.preference() => {
                    if !req.reply.is_closed() {
                        let result = self.preference(&req.key, req.value);
                        self.finish_request(req, result, false)?;
                    }
                }
            }
        }
    }

    async fn select(&mut self, req: &Request) -> Result<()> {
        let pair = self.pair(req.text.as_deref())?.clone();
        if self.connect(&pair).await? {
            // The catalog can miss that an inactive pair left and came back.
            self.restore.rearm(&pair.id);
        }
        self.preferred = Some(pair.id);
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
        if let Some(result) = self.local_command(req) {
            return result;
        }
        if self.state.already_connected(req) {
            return Ok(());
        }
        match req.key.as_str() {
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
            "connect" if self.state.session.status == "offline" => {
                let pair = self.pair(req.target.as_deref())?.clone();
                self.connect(&pair).await.map(drop)
            }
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
            ensure!(
                self.state.microphone.begin_control_refresh(),
                "Command unavailable"
            );
            self.state.shutdown_hd().await;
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
        if let Some(result) = self.local_command(req) {
            return result;
        }
        ensure!(
            self.state.session.status == "ready" || req.key == "disconnect",
            "Controls unavailable"
        );
        match (req.key.as_str(), link) {
            ("microphone", _) => self.choose_microphone_side(req.value, link).await,
            ("hdMicKeepOn", _) => self.keep_microphone_on(req.value),
            ("hdMicDefault", _) => self.default_input(req.value),
            ("hdMicDictation", _) => self.dictation(req.value),
            ("hdMic" | "hdMicStereo" | "hdMicMute" | "sessionHD" | "rememberHD" | "tryHD", _) => {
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
                | "resume" | "duck",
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
    async fn cancelling_the_preference_wait_keeps_device_commands_and_their_queue_slots() {
        use futures_util::FutureExt;
        use std::sync::Arc;
        use tokio::sync::{Semaphore, mpsc};

        let (tx, rx) = mpsc::channel(1);
        let mut requests = super::Requests::from(rx);
        let slots = Arc::new(Semaphore::new(1));
        let (mut req, _reply) = request("disconnect", 1);
        req.queue_slot = Some(slots.clone().try_acquire_owned().unwrap());
        tx.try_send(req).unwrap();

        // A BlueZ owner change can cancel Connect after the device command was read.
        assert!(requests.preference().now_or_never().is_none());
        assert_eq!(slots.available_permits(), 0);
        drop(tx);
        let queued = requests.recv().await.unwrap();
        assert_eq!(queued.key, "disconnect");
        assert_eq!(slots.available_permits(), 1);
    }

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
    async fn global_preferences_survive_a_pair_switch() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        for status in ["sync", "ready", "offline"] {
            app.state.session.status = status;
            app.prefs.setup = true;
            app.prefs.language = 0;
            app.prefs.indicator = false;
            for (key, value) in [("setup", 0), ("language", 2), ("indicator", 1)] {
                // The widget still names the pair it showed before the switch.
                let (mut edit, _reply) = request(key, value);
                edit.target = Some("previous".into());
                if status == "offline" {
                    app.idle_request(&edit).await.unwrap();
                } else {
                    let quit = app.link_request(&edit, None, None).await;
                    assert!(matches!(quit, Ok(false)), "{key} during {status}: {quit:?}");
                }
            }
            assert!(!app.prefs.setup);
            assert_eq!(app.prefs.language, 2);
            assert!(app.prefs.indicator);
        }
        let (mut pause, _reply) = request("pause", 0);
        pause.target = Some("previous".into());
        app.state.session.status = "ready";
        assert!(app.link_request(&pause, None, None).await.is_err());
    }
}
