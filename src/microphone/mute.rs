//! Mute the HD microphone. The worker sends silence, so nothing else can fail.
use std::sync::{Arc, Mutex, PoisonError};
use tokio::time::{Duration, Instant};

// An app can close and reopen its input during a call, and stereo can drop for a
// moment. Neither may unmute. EarPort also waits ten seconds.
const KEEP: Duration = Duration::from_secs(10);
// The AirPods can report one press twice. Track changes wait as long.
const SAME_PRESS: Duration = Duration::from_millis(350);

#[derive(Default)]
struct State {
    muted: bool,
    closed: Option<Instant>,
    pressed: Option<Instant>,
}

/// Shared by the session, which sets it, and the worker, which applies it.
#[derive(Clone, Default)]
pub struct Mute(Arc<Mutex<State>>);

impl Mute {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> bool {
        self.state().muted
    }

    pub fn set(&self, muted: bool) {
        self.state().muted = muted;
    }

    pub fn press(&self) {
        let mut state = self.state();
        if state.pressed.is_none_or(|at| at.elapsed() >= SAME_PRESS) {
            state.pressed = Some(Instant::now());
            state.muted = !state.muted;
        }
    }

    /// The app stopped reading.
    pub fn closed(&self) {
        self.state().closed.get_or_insert_with(Instant::now);
    }

    /// An app started reading. A new call starts unmuted.
    pub fn opened(&self) {
        let mut state = self.state();
        if state.closed.take().is_some_and(|at| at.elapsed() >= KEEP) {
            state.muted = false;
        }
    }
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
}
