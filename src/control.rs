use crate::Device;
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::BTreeMap;

/// A problem that stays until its own cause goes away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Warning {
    ModeChanged,
    ModeUnconfirmed,
    ModeRestore,
    Profile,
    Controls,
    MicrophoneSide,
    History,
    ProximityKeys,
    Settings,
}

impl Warning {
    fn message(self) -> &'static str {
        match self {
            Self::ModeChanged => "AirPods selected a different listening mode",
            Self::ModeUnconfirmed => "AirPods did not confirm the listening mode",
            Self::ModeRestore => "Could not restore listening settings",
            Self::Profile => "Could not apply listening profile",
            Self::Controls | Self::MicrophoneSide => "Could not send command",
            Self::History => "Battery history unavailable",
            Self::ProximityKeys => "Could not request proximity keys",
            Self::Settings => "Settings unavailable",
        }
    }
}

#[derive(Default, Serialize)]
pub struct Session {
    pub pause: bool,
    pub status: &'static str,
    #[serde(flatten, serialize_with = "crate::edits::publish_device")]
    pub device: Device,
    /// The panel has one label. It shows an unsaved choice first, then the
    /// newest warning.
    pub error: String,
    /// Oldest first.
    #[serde(skip)]
    warnings: Vec<Warning>,
    #[serde(skip)]
    save_errors: BTreeMap<String, (u8, String)>,
    #[serde(skip)]
    pub thresholds: crate::battery::Alerts,
    pub alerts: bool,
}

pub struct Event {
    pub pause: bool,
    pub connected: bool,
    pub low_charge: Option<u8>,
    pub mode: Option<u8>,
}

impl Session {
    pub fn new(status: &'static str, pause: bool) -> Self {
        Self {
            status,
            pause,
            ..Default::default()
        }
    }

    pub fn set_alerts(&mut self, enabled: bool) {
        if enabled != self.alerts {
            self.rearm_alerts();
            self.alerts = enabled;
        }
    }

    pub fn rearm_alerts(&mut self) {
        self.thresholds = Default::default();
    }

    // A control channel retry clears Readings but does not cross a battery threshold.
    pub fn retry(&mut self, status: &'static str) -> Self {
        Self {
            alerts: self.alerts,
            thresholds: std::mem::take(&mut self.thresholds),
            ..Self::new(status, false)
        }
    }

    pub fn pending_mode(&self) -> Option<u8> {
        self.device.pending_edits.mode()
    }

    pub fn ensure_mode_idle(&self) -> Result<()> {
        ensure!(
            self.pending_mode().is_none(),
            "Listening mode change in progress"
        );
        Ok(())
    }

    pub fn needs_mode(&self, desired: u8) -> bool {
        self.pending_mode()
            .or_else(|| self.device.settings.get("mode").copied())
            != Some(desired)
    }

    // Choosing the current Reading supersedes an expired edit without a write.
    pub fn keep_mode(&mut self) {
        if self.pending_mode().is_none() {
            self.device.pending_edits.discard("mode");
        }
        self.settle_mode_warnings();
    }

    pub fn sent(&mut self, key: &str, value: u8) {
        if key == "mode" {
            self.settle_mode_warnings();
            self.device.pending_edits.write("mode", value);
        } else {
            self.device.mark_sent(key, value);
        }
    }

    // A failed save cannot reject a write that already went out. SetFor must
    // return the revision so the widget keeps the choice until Wait catches up.
    pub fn report_control_save(&mut self, key: &str, value: u8, saved: Result<()>) {
        if let Err(error) = saved {
            self.save_errors
                .insert(key.to_owned(), (value, error.to_string()));
        } else {
            self.save_errors.remove(key);
        }
        self.show_error();
    }

    // A settings file can be saved without including a previously failed choice.
    pub fn reconcile_control_saves(
        &mut self,
        controls: &BTreeMap<String, u8>,
        microphone: Option<u8>,
    ) {
        self.save_errors.retain(|key, (value, _)| {
            let saved = if key == "microphone" {
                microphone
            } else {
                controls.get(key).copied()
            };
            saved != Some(*value)
        });
        self.show_error();
    }

    pub fn clear_save_errors(&mut self) {
        self.save_errors.clear();
        self.show_error();
    }

    /// Pairs each warning with whether its cause is active now. The session raises the
    /// two about an unexpected or missing mode Reading itself.
    pub fn show_warnings(&mut self, causes: impl IntoIterator<Item = (Warning, bool)>) {
        for (warning, active) in causes {
            if active {
                self.warn(warning);
            } else {
                self.resolve(warning);
            }
        }
    }

    /// A repeated warning keeps its place, so a retry cannot hide a newer one.
    fn warn(&mut self, warning: Warning) {
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
        self.show_error();
    }

    fn resolve(&mut self, warning: Warning) {
        self.warnings.retain(|&active| active != warning);
        self.show_error();
    }

    fn settle_mode_warnings(&mut self) {
        self.resolve(Warning::ModeChanged);
        self.resolve(Warning::ModeUnconfirmed);
    }

    fn show_error(&mut self) {
        let unsaved = self.save_errors.values().next();
        self.error = unsaved
            .map(|(_, message)| message.clone())
            .or_else(|| Some(self.warnings.last()?.message().to_owned()))
            .unwrap_or_default();
    }

    pub fn report(&mut self, frame: &[u8]) -> Option<Event> {
        let expected = self.pending_mode();
        let before = self.device.worn;
        if !self.device.receive(frame) {
            return None;
        }
        let connected = self.status == "sync";
        self.status = "ready";
        let mode = frame
            .starts_with(&[4, 0, 4, 0, 9, 0, crate::MODE])
            .then(|| self.device.settings["mode"]);
        if let Some(mode) = mode
            && self.pending_mode().is_none()
        {
            self.settle_mode_warnings();
            if expected.is_some_and(|expected| mode != expected) {
                self.warn(Warning::ModeChanged);
            }
        }
        let low_charge = if self.alerts && frame.starts_with(&[4, 0, 4, 0, 4, 0]) {
            self.thresholds.update(&self.device)
        } else {
            None
        };
        Some(Event {
            low_charge,
            connected,
            mode,
            pause: self.pause && before > self.device.worn,
        })
    }

    pub fn edit_deadline(&self) -> Option<std::time::Instant> {
        self.device.pending_edits.deadline()
    }

    pub fn expire_edits(&mut self, now: std::time::Instant) {
        let waiting = self.pending_mode().is_some();
        self.device.pending_edits.expire(now);
        if waiting && self.pending_mode().is_none() {
            self.warn(Warning::ModeUnconfirmed);
        }
    }

    pub fn expire(&mut self) -> Result<()> {
        ensure!(self.status != "sync", "No response AACP");
        Ok(())
    }
}
