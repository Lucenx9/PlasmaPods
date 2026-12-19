//! Pending edits: explicit choices sent for a setting that no matching reading has
//! confirmed yet (ADR-0002). Published per setting as `{"value": u8, "state": "sent" |
//! "unconfirmed"}` under `device.pendingEdits`. A setting without an entry has no
//! pending edit: show its reading, then the saved choice, then the widget default.
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How long a write waits for its reading before the session marks it unconfirmed.
const READING_WAIT: Duration = Duration::from_secs(4);

#[derive(Default, Debug, Serialize, PartialEq)]
pub struct PendingEdits(BTreeMap<&'static str, PendingEdit>);

#[derive(Debug, Serialize)]
struct PendingEdit {
    value: u8,
    state: State,
    /// Writes no reading has answered yet, oldest first. The last one is `value`.
    #[serde(skip)]
    writes: Vec<u8>,
    /// A newer write restarts the wait.
    #[serde(skip)]
    deadline: Instant,
}

// Equal edits wait for the same readings. Ignoring the deadline lets protocol tests
// compare devices built a moment apart.
impl PartialEq for PendingEdit {
    fn eq(&self, other: &Self) -> bool {
        (self.value, &self.state, &self.writes) == (other.value, &other.state, &other.writes)
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum State {
    Sent,
    Unconfirmed,
}

impl PendingEdits {
    pub(crate) fn write(&mut self, key: &'static str, value: u8) {
        let deadline = Instant::now() + READING_WAIT;
        let edit = self.0.entry(key).or_insert(PendingEdit {
            value,
            state: State::Sent,
            writes: Vec::new(),
            deadline,
        });
        edit.value = value;
        edit.state = State::Sent;
        edit.writes.push(value);
        edit.deadline = deadline;
    }

    /// Readings carry no request ID. One that equals the latest write confirms the
    /// edit. One that equals an earlier write answers that write and those before it,
    /// so later writes stay pending. One that equals no write answers them all.
    pub(crate) fn reading(&mut self, key: &str, value: u8) {
        let Some(edit) = self.0.get_mut(key) else {
            return;
        };
        if edit.state == State::Unconfirmed {
            self.0.remove(key);
            return;
        }
        // Allow Off gates access to Off mode. A rejected earlier write can return
        // the latest value, so count one Reading per write before confirming it.
        if key == "allowOff" && edit.writes.len() > 1 {
            edit.writes.remove(0);
            return;
        }
        match edit.writes.iter().position(|&write| write == value) {
            Some(answered) if value != edit.value => {
                edit.writes.drain(..=answered);
            }
            _ => {
                self.0.remove(key);
            }
        }
    }

    pub(crate) fn is_sent(&self, key: &str) -> bool {
        self.0
            .get(key)
            .is_some_and(|edit| edit.state == State::Sent)
    }

    pub fn is_unconfirmed(&self, key: &str) -> bool {
        self.0
            .get(key)
            .is_some_and(|edit| edit.state == State::Unconfirmed)
    }

    pub(crate) fn discard(&mut self, key: &str) {
        self.0.remove(key);
    }

    /// When the earliest sent edit runs out of time, if any.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        let sent = self.0.values().filter(|edit| edit.state == State::Sent);
        sent.map(|edit| edit.deadline).min()
    }

    /// Edits past their deadline keep the explicit choice but become unconfirmed.
    /// Any later reading then replaces them.
    pub(crate) fn expire(&mut self, now: Instant) {
        for edit in self.0.values_mut() {
            if edit.state == State::Sent && edit.deadline <= now {
                edit.state = State::Unconfirmed;
                edit.writes = vec![edit.value];
            }
        }
    }
}
