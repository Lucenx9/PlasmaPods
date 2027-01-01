use super::{App, Published, State, connection::PairRestore, watch};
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
        self.duck_resume_limit = plasmapods::audio::LOST_END.as_secs();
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
    // A warning lasts as long as its cause, across control channel retries too. When
    // several causes start together, the panel shows the last one listed here.
    fn warnings(&self) -> [(Warning, bool); 7] {
        let state = &self.state;
        // After a disconnect or a switch, the old pair stays current until the next catalog read.
        let in_use = matches!(state.session.status, "sync" | "unavailable" | "ready");
        let pair = state.current.as_ref().filter(|_| in_use);
        let restore = pair.and_then(|id| self.restore.pairs.get(id));
        let failed = |check: fn(&PairRestore) -> bool| restore.is_some_and(check);
        let rule = failed(|pair| pair.trigger.blocked.or(pair.trigger.failed).is_some());
        let keys = state.proximity && failed(|pair| pair.keys_failed);
        let side = state.microphone_side.is_some() && failed(PairRestore::microphone_failed);
        [
            (Warning::Settings, self.prefs.ensure_loaded().is_err()),
            (Warning::History, in_use && state.history.unsaved),
            (Warning::ProximityKeys, keys),
            (Warning::Profile, rule),
            (Warning::ModeRestore, failed(PairRestore::mode_failed)),
            (Warning::MicrophoneSide, side),
            (Warning::Controls, failed(PairRestore::controls_failed)),
        ]
    }

    pub(super) fn publish(&mut self) -> Result<()> {
        self.announce_connection();
        let proximity_pairs = if self.prefs.may_need_proximity(self.state.pairs.len()) {
            self.state.pairs.as_slice()
        } else {
            &[]
        };
        if !self.state.demo {
            // The worker still needs the empty target list after the last opt-out.
            self.nearby.configure(proximity_pairs, &self.prefs);
        }
        if !self.state.lid_popup
            && let Some(id) = &self.state.current
        {
            self.nearby.dismiss_opening(id);
        }
        self.state.nearby_ids = proximity_pairs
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
        self.state.can_refresh = self.can_refresh();
        let edits = &self.state.session.device.pending_edits;
        self.state.can_refresh_one = self.state.can_refresh && edits.is_unconfirmed("one");
        let warnings = self.warnings();
        self.state.session.show_warnings(warnings);
        self.state.publish(&self.tx)
    }
}
