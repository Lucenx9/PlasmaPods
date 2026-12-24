use super::{App, Link, Request, Startup};
use crate::preferences::Controls;
use anyhow::{Context, Result};
use plasmapods::Warning;
use tokio::time::{Duration, Instant};

const CYCLE_OFF: u8 = 1;
// Some AirPods Pro never report these, so a refresh may not confirm them.
const MAY_NOT_REPORT: [&str; 3] = ["allowOff", "cycle", "microphone"];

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

    pub(super) fn is_listening(&self) -> bool {
        matches!(
            self.control_key(),
            "profileApply" | "mode" | "level" | "personal" | "conversation"
        )
    }

    // Restoring the mode leaves other listening settings alone, so they can change meanwhile.
    pub(super) fn consumes_restore(&self) -> bool {
        matches!(self.control_key(), "mode" | "profileApply" | "restore")
    }
}

impl App<'_> {
    pub(super) fn apply_saved_controls(&mut self, microphone: Option<u8>) {
        self.state.saved_controls = self.prefs.controls(self.preference_key().as_deref());
        self.state.microphone_side = microphone.filter(|side| *side <= 2);
        self.state
            .session
            .reconcile_control_saves(&self.saved_choices(), self.state.microphone_side);
    }

    pub(super) async fn choose_control(
        &mut self,
        key: &str,
        value: u8,
        link: Option<&Link>,
    ) -> Result<()> {
        self.control(key, value, link).await?;
        if key == "mode" && self.state.session.pending_mode().is_some() {
            self.pair_restore().save_pending_mode = Some(value);
        } else {
            self.save_manual_choice(key, value);
        }
        Ok(())
    }

    fn save_manual_choice(&mut self, key: &str, value: u8) {
        let saved = self.remember_control(key, value);
        // A pinned preset can skip the save without resolving a manual choice.
        if saved.is_err() || self.saved_choices().get(key) == Some(&value) {
            self.state.session.report_control_save(key, value, saved);
        }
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

    // A late Reading can answer an earlier edit while the new mode is still sent.
    pub(super) fn confirm_manual_mode(&mut self, reported: Option<u8>) {
        if reported.is_none() || self.state.session.pending_mode().is_some() {
            return;
        }
        let Some(mode) = self.pair_restore().save_pending_mode.take() else {
            return;
        };
        if reported == Some(mode) {
            self.save_manual_choice("mode", mode);
        }
    }

    pub(super) fn edit_deadline(&self) -> Option<Instant> {
        self.state.session.edit_deadline().map(Instant::from_std)
    }

    pub(super) fn expire_edits(&mut self) {
        self.state.session.expire_edits(std::time::Instant::now());
    }

    fn refresh_can_confirm(&self) -> bool {
        let device = &self.state.session.device;
        device.model.is_some_and(|model| {
            model.controls.iter().any(|&key| {
                // The mode is reported without a refresh.
                key != "mode"
                    && device.pending_edits.is_unconfirmed(key)
                    && (!MAY_NOT_REPORT.contains(&key) || device.settings.contains_key(key))
            })
        })
    }

    // The AirPods confirm most changes only when a control session opens. A fresh
    // one must leave HD alone and keep the Bluetooth connection's replay history.
    // Recheck when handling the button press.
    pub(super) fn can_refresh(&self) -> bool {
        let state = &self.state;
        let session = &state.session;
        !state.demo
            && session.status == "ready"
            && self.refresh_can_confirm()
            && session.edit_deadline().is_none()
            && state.remembered_hd.is_none()
            && (!state.microphone.offered() || state.microphone.can_enable())
            && state
                .current
                .as_ref()
                .and_then(|id| self.restore.pairs.get(id))
                .is_some_and(|pair| pair.replayed)
    }

    // Requesting notifications again may elicit otherwise missing reports.
    // Coalesce a reconnect batch or slider changes into one readback per burst.
    pub(super) fn schedule_readback(&mut self, key: &str) {
        let edits = &self.state.session.device.pending_edits;
        if edits.control(key).is_some() {
            self.state.readback_at = Some(Instant::now() + Duration::from_millis(350));
        }
    }

    pub(super) async fn request_missing_reports(&mut self, link: &Link) {
        self.state.readback_at = None;
        if self.state.session.device.pending_edits.has_controls() {
            // Ask for Readings only. Never repeat the write.
            let _ = link.request_reports().await;
        }
    }

    pub(super) async fn after_request(&mut self, req: &Request, quit: bool, startup: &mut Startup) {
        if req.key == "forgetPair" {
            startup.one_at = None;
            self.consume_restore(startup);
            return;
        }
        if req.consumes_restore() {
            self.consume_restore(startup);
        } else if !quit {
            self.schedule_restore(startup);
        }
        match req.control_key() {
            "one" => startup.one_at = None,
            // A manual permission change supersedes only cycles that depend on Off.
            "allowOff" => {
                let waiting = &mut self.pair_restore().waiting;
                if waiting
                    .get("cycle")
                    .is_some_and(|mask| mask & CYCLE_OFF != 0)
                {
                    waiting.remove("cycle");
                }
            }
            // Pinning or unpinning can replace a choice that is still waiting.
            "restore" => {
                let saved = self.saved_choices();
                let waiting = &mut self.pair_restore().waiting;
                waiting.retain(|key, value| saved.get(key) == Some(value));
            }
            _ => {}
        }
        self.resolve_replay_warning();
        match req.key.as_str() {
            "duck" | "duckMode" | "duckResume" => self.restore_volume().await,
            "pauseLast" => self.playback.cancel_resume(),
            _ => {}
        }
    }

    pub(super) fn schedule_restore(&mut self, startup: &mut Startup) {
        if self.pair_restore().mode_done || self.state.session.device.model.is_none() {
            return;
        }
        // Late reports can unlock the saved mode. Start the settling interval once
        // it is available and cancel it again if a prerequisite disappears.
        if self.restore_mode().is_some() {
            startup
                .restore_at
                .get_or_insert_with(|| Instant::now() + Duration::from_secs(1));
        } else {
            startup.restore_at = None;
        }
    }

    fn mode_ready(&self, mode: u8) -> Option<u8> {
        let device = &self.state.session.device;
        device.settings.get("mode")?;
        device.command("mode", mode)?;
        Some(mode)
    }

    pub(super) fn restore_mode(&self) -> Option<u8> {
        let mode = self
            .prefs
            .get(self.preference_key().as_deref())
            .preset
            .map(|preset| preset.mode)
            .or_else(|| self.state.saved_controls.get("mode").copied())?;
        self.mode_ready(mode)
    }

    // An AACP retry on the same Bluetooth link keeps profile and device changes.
    pub(super) async fn replay_saved(&mut self, link: Option<&Link>, startup: &mut Startup) {
        if !self.pair_restore().microphone_done {
            self.pair_restore().microphone_done = self.restore_microphone_side(link).await;
        }
        let restore = self.restore.pair(self.state.current.as_deref());
        if restore.replayed {
            // Stem presses need local consent even when no write is due.
            self.state.session.device.stem = restore.stem;
        } else {
            let waiting = self.saved_device_controls();
            let restore = self.pair_restore();
            restore.replayed = true;
            restore.waiting = waiting;
            // A full replay starts again from the saved choices.
            restore.stem = false;
        }
        // The initial one-AirPod Reading can already be queued behind the model.
        if self.pair_restore().waiting.contains_key("one")
            && self.state.session.device.supports("one")
        {
            startup.one_at = Some(Instant::now() + Duration::from_millis(350));
        }
        self.retry_waiting(startup, link).await;
    }

    pub(super) async fn restore_one(&mut self, startup: &mut Startup, link: Option<&Link>) {
        startup.one_at = None;
        if let Some((key, value)) = self.pair_restore().waiting.remove_entry("one")
            && self.state.saved_controls.get(&key) == Some(&value)
        {
            let failed = self
                .replay_controls(Controls::from([(key, value)]), link)
                .await;
            self.pair_restore().waiting.extend(failed);
        }
        self.resolve_replay_warning();
    }

    pub(super) fn resolve_replay_warning(&mut self) {
        let device = &self.state.session.device;
        let restore = self.restore.pair(self.state.current.as_deref());
        let side = self.state.microphone_side;
        let side_done = side.is_none() || device.settings.get("microphone") == side.as_ref();
        restore
            .failed
            .retain(|key| restore.waiting.contains_key(key));
        if restore.failed.is_empty() {
            self.state.session.resolve(Warning::Controls);
        } else {
            self.state.session.warn(Warning::Controls);
        }
        if side_done {
            restore.microphone_done = true;
            self.state.session.resolve(Warning::MicrophoneSide);
        }
    }

    // A pinned preset hides the manual choices it covers.
    fn saved_choices(&self) -> Controls {
        let mut choices = self.state.saved_controls.clone();
        if let Some(preset) = self.prefs.get(self.preference_key().as_deref()).preset {
            choices.extend(preset.controls());
        }
        choices
    }

    fn saved_device_controls(&self) -> Controls {
        let mut choices = self.saved_choices();
        // Mode waits for initial readings and can stay unavailable. The rest cannot wait for it.
        choices.remove("mode");
        choices
    }

    pub(super) async fn restore_controls(&mut self, link: Option<&Link>) -> Controls {
        self.replay_controls(self.saved_device_controls(), link)
            .await
    }

    pub(super) async fn retry_waiting(&mut self, startup: &mut Startup, link: Option<&Link>) {
        let mut choices = std::mem::take(&mut self.pair_restore().waiting);
        if choices.is_empty() {
            return;
        }
        // Preferences can be erased even if deleting a separate history file failed.
        let saved = self.saved_device_controls();
        choices.retain(|key, value| saved.get(key) == Some(value));
        if self.state.session.device.settings.contains_key("one") {
            startup.one_at = None;
        }
        let one = startup.one_at.and_then(|_| choices.remove_entry("one"));
        let mut waiting = self.replay_controls(choices, link).await;
        waiting.extend(one);
        self.pair_restore().waiting = waiting;
    }

    fn can_wait(&self, key: &str, value: u8) -> bool {
        let device = &self.state.session.device;
        match key {
            "optimized" => true,
            "cycle" if value & !device.cycle_mask() == CYCLE_OFF => {
                // An initial Off-disabled report can precede the reply to a saved
                // enable. Keep waiting in that case. Only command() can unlock Off.
                let permission = self
                    .state
                    .saved_controls
                    .get("allowOff")
                    .or_else(|| device.settings.get("allowOff"));
                device.supports("allowOff") && permission != Some(&0)
            }
            _ => false,
        }
    }

    async fn replay_controls(&mut self, choices: Controls, link: Option<&Link>) -> Controls {
        let mut waiting = Controls::new();
        // Sorted keys apply allowOff before cycle. Only a report can unlock Off or optimized.
        for (key, value) in choices {
            let device = &self.state.session.device;
            if !device.supports(&key) || device.settings.get(key.as_str()) == Some(&value) {
                continue;
            }
            if device.command(&key, value).is_none() {
                waiting.extend(self.can_wait(&key, value).then_some((key, value)));
                continue;
            }
            if self.control(&key, value, link).await.is_err() {
                self.pair_restore().failed.insert(key.clone());
                self.state.session.warn(Warning::Controls);
                // The next report or AACP session retries the write.
                waiting.insert(key, value);
            }
        }
        waiting
    }
}
