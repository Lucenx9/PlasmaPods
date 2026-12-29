use super::{Microphone, Request, Serialize};
use anyhow::{Result, ensure};
use std::sync::atomic::Ordering::Relaxed;

/// Permission and decoded audio for one explicitly started input.
#[derive(Default, Serialize)]
pub(super) struct Trial {
    pub(super) dictation: bool,
    aac: bool,
    opus: bool,
}

impl Microphone {
    pub fn offer_trial(&mut self) {
        self.trial.get_or_insert_default();
    }

    pub fn trial_active(&self) -> bool {
        self.trial.is_some() && !self.idle()
    }

    // A delayed or repeated stop cannot forget a saved choice or stop regular HD.
    pub fn trial_request(&self, value: u8) -> Result<Request> {
        ensure!(self.trial.is_some(), "Command unavailable");
        match value {
            0 => Ok(Request::Off),
            1 => Ok(Request::Trial { dictation: false }),
            2 => Ok(Request::Trial { dictation: true }),
            _ => anyhow::bail!("Command unavailable"),
        }
    }

    pub(super) fn authorize(&mut self, request: &Request) -> Result<()> {
        ensure!(self.phase.is_some(), "Command unavailable");
        match request {
            Request::Off => {}
            Request::Trial { dictation } => {
                ensure!(self.trial.is_some() && self.idle(), "Command unavailable");
                self.trial = Some(Trial {
                    dictation: *dictation,
                    ..Trial::default()
                });
            }
            _ => ensure!(self.offers_setup(), "Command unavailable"),
        }
        Ok(())
    }

    pub(super) fn snapshot_stats(&mut self) {
        self.snapshot = serde_json::to_value(self.stats.as_ref()).ok();
        if let Some(trial) = &mut self.trial {
            trial.aac = self.stats.aac_units.load(Relaxed) > 0;
            trial.opus = self.stats.opus_decoded.load(Relaxed);
        }
    }
}
