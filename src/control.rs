use crate::Device;
use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Default, Serialize)]
pub struct Session {
    pub pause: bool,
    pub status: &'static str,
    pub device: Device,
    pub pending: Option<u8>,
    pub error: String,
}

pub struct Event {
    pub pause: bool,
    pub connected: bool,
}

impl Session {
    pub fn new(status: &'static str, pause: bool) -> Self {
        Self {
            status,
            pause,
            ..Default::default()
        }
    }

    pub fn needs_mode(&self, desired: u8) -> bool {
        self.pending
            .or_else(|| self.device.settings.get("mode").copied())
            != Some(desired)
    }
    pub fn sent(&mut self, key: &str, value: u8) {
        if key == "mode" {
            self.error.clear();
            self.pending = Some(value);
        } else {
            self.device.mark_sent(key, value);
        }
    }

    pub fn report(&mut self, frame: &[u8]) -> Option<Event> {
        let before = self.device.worn;
        if !self.device.receive(frame) {
            return None;
        }
        let connected = self.status == "sync";
        self.status = "ready";
        if frame.starts_with(&[4, 0, 4, 0, 9, 0, crate::MODE]) {
            self.error.clear();
            if let Some(expected) = self.pending.take()
                && self.device.settings["mode"] != expected
            {
                self.error = "Le cuffie hanno selezionato una modalità diversa".into();
            }
        }
        Some(Event {
            connected,
            pause: self.pause && before > self.device.worn,
        })
    }

    pub fn expire(&mut self) -> Result<()> {
        ensure!(self.status != "sync", "Nessuna risposta AACP");
        if self.pending.take().is_some() {
            self.error = "Modalità non confermata dalle cuffie".into();
        }
        Ok(())
    }
}
