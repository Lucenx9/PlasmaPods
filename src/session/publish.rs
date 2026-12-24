use super::{App, Published, State, watch};
use anyhow::Result;
use plasmapods::Warning;

impl State {
    // A long poll may skip every snapshot between two ready sessions.
    pub(super) fn next_session_revision(&self) -> u64 {
        if self.session.status == "ready" {
            self.revision + 1
        } else {
            self.session_revision
        }
    }

    fn publish(&mut self, tx: &watch::Sender<Published>) -> Result<()> {
        self.modes = self.session.device.available_modes();
        self.cycle_mask = self.session.device.cycle_mask();
        let mut next = Published {
            json: serde_json::to_string(self)?,
            current: self.current.clone(),
            serials: self.session.device.details.serials.clone(),
        };
        // Private serials can change without changing the JSON returned by Wait.
        if next.json != tx.borrow().json {
            self.revision += 1;
            next.json = serde_json::to_string(self)?;
        }
        if next != *tx.borrow() {
            tx.send_replace(next);
        }
        Ok(())
    }
}

impl App<'_> {
    pub(super) fn publish(&mut self) -> Result<()> {
        if !self.state.demo {
            self.nearby.configure(&self.state.pairs, &self.prefs);
        }
        if !self.state.lid_popup
            && let Some(id) = &self.state.current
        {
            self.nearby.dismiss_opening(id);
        }
        self.state.nearby_ids = self
            .state
            .pairs
            .iter()
            .filter(|pair| self.prefs.get(Some(&pair.preference_key())).proximity)
            .map(|pair| pair.id.clone())
            .collect();
        // Acknowledge the shared wakeup before reading the wallet worker's result.
        self.state.nearby = self.nearby.snapshots(&self.state.nearby_ids);
        let removed = self.nearby.take_removed();
        if !self.state.demo && !removed.is_empty() {
            // If cleanup fails, the next save clears the marker. A restart can
            // conservatively offer a retry, but must never enable proximity.
            let _ = self.prefs.removed_keys(&removed);
        }
        self.state.key_removals = self.nearby.removals(&self.state.pairs);
        self.state.history = self.history.view(
            self.preference_key().as_deref(),
            self.state.history_enabled,
            self.state.demo,
        );
        if !self.state.history.unavailable {
            self.state.session.resolve(Warning::History);
        }
        self.state.can_refresh = self.can_refresh();
        let edits = &self.state.session.device.pending_edits;
        self.state.can_refresh_one = self.state.can_refresh && edits.is_unconfirmed("one");
        self.state.publish(&self.tx)
    }
}
