//! Mute the HD microphone. The worker sends silence, so nothing else can fail.
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};
use tokio::time::{Duration, Instant};

// An app can close and reopen its input during a call, and stereo can drop for a
// moment. Neither may unmute. EarPort also waits ten seconds.
const KEEP: Duration = Duration::from_secs(10);
// The AirPods can report one press twice. Track changes wait as long.
const SAME_PRESS: Duration = Duration::from_millis(350);

#[derive(Default)]
struct State {
    // Odd while muted.
    changes: u64,
    // The count for audio read from the link.
    arriving: u64,
    closed: Option<Instant>,
    pressed: Option<Instant>,
    /// Exists while muted, so that a restart does not unmute a call.
    marker: Option<PathBuf>,
}

impl State {
    fn muted(&self) -> bool {
        self.changes % 2 == 1
    }

    // The mute itself works without the marker, so a failure only matters if the
    // service then restarts during this call.
    fn change(&mut self, muted: bool) {
        self.changes += u64::from(muted != self.muted());
        let Some(marker) = &self.marker else { return };
        if muted {
            let _ = fs::File::create(marker);
        } else {
            let _ = fs::remove_file(marker);
        }
    }
}

/// Shared by the session, which sets it, and the worker, which applies it.
#[derive(Clone, Default)]
pub struct Mute(Arc<Mutex<State>>);

impl Mute {
    /// The marker tells when the mute began, not when the app stopped reading, so a
    /// restart counts as the end of the recording.
    pub fn restored(marker: PathBuf) -> Self {
        Self(Arc::new(Mutex::new(State {
            changes: marker.exists().into(),
            arriving: 0,
            closed: Some(Instant::now()),
            pressed: None,
            marker: Some(marker),
        })))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> bool {
        self.state().muted()
    }

    /// How often the mute changed. Audio that arrived at another count stays silent.
    pub fn changes(&self) -> u64 {
        self.state().changes
    }

    pub fn set(&self, muted: bool) {
        self.state().change(muted);
    }

    pub fn press(&self) {
        let mut state = self.state();
        if state.pressed.is_none_or(|at| at.elapsed() >= SAME_PRESS) {
            state.pressed = Some(Instant::now());
            let muted = !state.muted();
            state.change(muted);
        }
    }

    pub fn arriving(&self) -> u64 {
        self.state().arriving
    }

    /// Nothing is left to read, so what comes next was said after the last change.
    pub fn caught_up(&self) {
        let mut state = self.state();
        state.arriving = state.changes;
    }

    /// The app stopped reading.
    pub fn closed(&self) {
        self.state().closed.get_or_insert_with(Instant::now);
    }

    /// An app started reading. A new call starts unmuted.
    pub fn opened(&self) {
        let mut state = self.state();
        if let Some(closed) = state.closed.take() {
            // The socket may still contain audio from the previous reader,
            // even after a STOP. Preserve the mute bit until the link drains.
            state.changes += 2;
            if closed.elapsed() >= KEEP {
                state.change(false);
            }
        }
    }
}

/// Whether audio that arrived at one count is silent at the current one.
pub fn silences(current: u64, arrived: u64) -> bool {
    current % 2 == 1 || arrived != current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_mute_outlives_a_reopened_input_but_not_the_call() {
        let mute = Mute::default();
        mute.opened();
        mute.press();
        for (pause, muted) in [(9, true), (9, true), (10, false)] {
            mute.closed();
            tokio::time::advance(Duration::from_secs(pause - 1)).await;
            // Stopping the worker later does not restart the wait.
            mute.closed();
            tokio::time::advance(Duration::from_secs(1)).await;
            mute.opened();
            assert_eq!(mute.get(), muted, "{pause} s");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_mute_outlives_a_restart_but_not_the_call() {
        let dir = tempfile::tempdir().unwrap();
        let start = || Mute::restored(dir.path().join("muted"));
        let mute = start();
        assert!(!mute.get());
        mute.opened();
        mute.press();
        // The service can restart again before the app comes back.
        for (pause, muted) in [(9, true), (9, true), (10, false)] {
            let mute = start();
            tokio::time::advance(Duration::from_secs(pause)).await;
            mute.opened();
            assert_eq!(mute.get(), muted, "{pause} s");
        }
        assert!(!start().get(), "the end of the call ends it for good");
        for muted in [true, false] {
            start().set(muted);
            assert_eq!(start().get(), muted);
        }
    }
}
