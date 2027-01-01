//! Mute the HD microphone. The worker sends silence, so nothing else can fail.
//! The input's own mute follows, and a mute made in a mixer counts here too.
use std::{convert::Infallible, fs, path::PathBuf};
use tokio::{
    sync::watch,
    time::{Duration, Instant},
};

// An app can close and reopen its input during a call, and stereo can drop for a
// moment. Neither may unmute. EarPort also waits ten seconds.
const KEEP: Duration = Duration::from_secs(10);
// The AirPods can report one press twice. Track changes wait as long.
const SAME_PRESS: Duration = Duration::from_millis(350);
// WirePlumber restores the saved mute of a new input. An unmute here would be undone
// before that, and a saved unmute can be older than the mute held here.
const RESTORE: Duration = Duration::from_secs(2);
// Longer than the three seconds that opening the input can take.
const OPENING: Duration = Duration::from_secs(5);

#[derive(Default)]
struct State {
    // Odd while muted.
    changes: u64,
    // The count for audio read from the link.
    arriving: u64,
    closed: Option<Instant>,
    pressed: Option<Instant>,
    /// Muted in a mixer. The end of a call does not undo it.
    in_mixer: bool,
    /// Until then, an unmute of the input can be WirePlumber's.
    held: Option<Instant>,
    /// Exists while muted here, so that a restart does not unmute a call.
    marker: Option<PathBuf>,
}

impl State {
    fn muted(&self) -> bool {
        self.changes % 2 == 1
    }

    // The mute itself works without the marker, so a failure only matters if the
    // service then restarts during this call.
    fn change(&mut self, muted: bool, in_mixer: bool) {
        // A repeat must not decide again when the mute ends.
        if muted == self.muted() {
            return;
        }
        self.changes += 1;
        self.in_mixer = muted && in_mixer;
        let Some(marker) = &self.marker else { return };
        if muted && !in_mixer {
            let _ = fs::File::create(marker);
        } else {
            let _ = fs::remove_file(marker);
        }
    }

    /// When the call is over and its mute ends.
    fn ends(&self) -> Option<Instant> {
        let closed = self.closed.filter(|_| self.muted() && !self.in_mixer);
        closed.map(|closed| closed + KEEP)
    }

    fn end_call(&mut self) {
        if self.ends().is_some_and(|end| end <= Instant::now()) {
            self.change(false, false);
        }
    }
}

/// Shared by the session, which sets it, and the worker, which applies it.
#[derive(Clone, Default)]
pub struct Mute(watch::Sender<State>);

impl Mute {
    /// The marker tells when the mute began, not when the app stopped reading, so a
    /// restart counts as the end of the recording.
    pub fn restored(marker: PathBuf) -> Self {
        Self(watch::Sender::new(State {
            changes: marker.exists().into(),
            closed: Some(Instant::now()),
            marker: Some(marker),
            ..State::default()
        }))
    }

    fn update(&self, change: impl FnOnce(&mut State)) {
        self.0.send_if_modified(|state| {
            let before = (state.changes, state.ends());
            change(state);
            before != (state.changes, state.ends())
        });
    }

    /// Wakes the session after a change it did not make.
    pub fn watch(&self) -> impl AsyncFnMut() + use<> {
        let mut state = self.0.subscribe();
        async move || {
            if state.changed().await.is_err() {
                std::future::pending().await
            }
        }
    }

    pub fn get(&self) -> bool {
        self.0.borrow().muted()
    }

    /// How often the mute changed. Audio that arrived at another count stays silent.
    pub fn changes(&self) -> u64 {
        self.0.borrow().changes
    }

    pub fn set(&self, muted: bool) {
        self.update(|state| state.change(muted, false));
    }

    pub fn press(&self) {
        self.update(|state| {
            if state.pressed.is_none_or(|at| at.elapsed() >= SAME_PRESS) {
                state.pressed = Some(Instant::now());
                state.change(!state.muted(), false);
            }
        });
    }

    /// The input's own mute changed.
    pub fn mixer(&self, muted: bool) {
        self.0.send_if_modified(|state| {
            if muted == state.muted() {
                return false;
            }
            let held = state.held.is_some_and(|end| end > Instant::now());
            // Without a change, `follow` mutes the input again.
            if muted || !held {
                state.change(muted, true);
            }
            true
        });
    }

    /// Call before the input exists, because its first changes do not wait for `follow`.
    pub fn hold(&self) {
        self.update(|state| state.held = Some(Instant::now() + OPENING));
    }

    /// Keeps the input's own mute like this one. Also ends a mute soon after its call,
    /// so that a mixer neither shows nor saves it for the next one.
    pub async fn follow(&self, apply: impl Fn(bool)) -> Infallible {
        let restored = Instant::now() + RESTORE;
        self.update(|state| state.held = Some(restored));
        let mut state = self.0.subscribe();
        loop {
            // `apply` can report back through `mixer`, so release the state first.
            let (muted, ends) = {
                let state = state.borrow_and_update();
                (state.muted(), state.ends())
            };
            apply(muted);
            let end = ends.map(|end| tokio::time::sleep_until(end.max(restored)));
            tokio::select! {
                // The sender is this one, so it cannot close.
                _ = state.changed() => {}
                () = async { end.unwrap().await }, if ends.is_some() => self.update(State::end_call),
            }
        }
    }

    pub fn arriving(&self) -> u64 {
        self.0.borrow().arriving
    }

    /// Nothing was left to read after this many changes. Count them before looking,
    /// because a mixer can change the mute in between.
    pub fn caught_up(&self, changes: u64) {
        self.update(|state| state.arriving = changes);
    }

    /// The app stopped reading.
    pub fn closed(&self) {
        self.update(|state| {
            state.closed.get_or_insert_with(Instant::now);
        });
    }

    /// An app started reading. A new call starts unmuted, except after a mute in a mixer.
    pub fn opened(&self) {
        self.update(|state| {
            state.end_call();
            if state.closed.take().is_some() {
                // The socket may still contain audio from the previous reader,
                // even after a STOP. Preserve the mute bit until the link drains.
                state.changes += 2;
            }
        });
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

    #[tokio::test(start_paused = true)]
    async fn a_mute_made_in_the_mixer_outlives_the_call() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("muted");
        let mute = Mute::restored(marker.clone());
        mute.opened();
        mute.mixer(true);
        // A widget that has not seen it yet can repeat it.
        mute.set(true);
        assert!(!marker.exists(), "WirePlumber restores this one");
        mute.closed();
        tokio::time::advance(KEEP).await;
        mute.opened();
        assert!(mute.get());
        // The stem can undo it. The next mute then ends with the call as usual.
        mute.press();
        assert!(!mute.get());
        mute.set(true);
        // The mixer repeats what it was told.
        mute.mixer(true);
        mute.closed();
        tokio::time::advance(KEEP).await;
        mute.opened();
        assert!(!mute.get());
    }

    #[tokio::test(start_paused = true)]
    async fn the_mixer_shows_the_mute_until_the_call_is_over() {
        let mute = Mute::default();
        let shown = watch::Sender::new(None);
        // The call ended long before the input came back, so only the restore counts.
        mute.set(true);
        mute.closed();
        tokio::time::advance(KEEP * 2).await;
        let steps = async {
            let after = async |seconds, expected| {
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                assert_eq!(*shown.borrow(), Some(expected));
                assert_eq!(mute.get(), expected);
            };
            after(1, true).await;
            after(2, false).await;
            mute.opened();
            mute.press();
            after(60, true).await;
            mute.closed();
            after(9, true).await;
            mute.opened();
            after(60, true).await;
            mute.closed();
            after(11, false).await;
            mute.mixer(true);
            after(60, true).await;
        };
        tokio::select! {
            never = mute.follow(|muted| { shown.send_replace(Some(muted)); }) => match never {},
            () = steps => {}
        }
    }

    #[tokio::test(start_paused = true)]
    async fn restoring_an_old_unmute_cannot_open_the_microphone() {
        for (before, in_mixer) in [(true, false), (false, false), (false, true)] {
            let mute = Mute::default();
            mute.set(before);
            let input = std::cell::Cell::new(false);
            let steps = async {
                tokio::time::sleep(Duration::from_millis(1)).await;
                if in_mixer {
                    mute.mixer(true);
                } else {
                    mute.set(true);
                }
                for (seconds, muted) in [(1, true), (2, false)] {
                    tokio::time::sleep(Duration::from_secs(seconds)).await;
                    assert!(input.get());
                    input.set(false);
                    mute.mixer(false);
                    tokio::time::sleep(Duration::from_millis(1)).await;
                    assert_eq!((mute.get(), input.get()), (muted, muted));
                }
            };
            tokio::select! {
                never = mute.follow(|muted| input.set(muted)) => match never {},
                () = steps => {}
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_old_unmute_can_arrive_while_the_input_opens() {
        let mute = Mute::default();
        mute.hold();
        mute.mixer(true);
        tokio::time::advance(Duration::from_secs(3)).await;
        mute.mixer(false);
        assert!(mute.get());
    }

    #[test]
    fn an_unmute_after_the_link_was_empty_does_not_count_for_what_follows() {
        let mute = Mute::default();
        mute.mixer(true);
        let empty = mute.changes();
        // Words arrive here, and the mixer unmutes before the session goes on.
        mute.mixer(false);
        mute.caught_up(empty);
        assert!(silences(mute.changes(), mute.arriving()));
    }
}
