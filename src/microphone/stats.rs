use serde::Serialize;
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Duration,
};

// One set per HD input. Only phase transitions publish a snapshot, so the
// sample rate and the desktop's state update rate stay independent.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Stats {
    pub(super) aac_units: AtomicU64,
    pub(super) aac_repeats: AtomicU64,
    pub(super) aac_damaged: AtomicU64,
    pub(super) aac_errors: AtomicU64,
    pub(super) aac_drops: AtomicU64,
    pub(super) opus_frames: AtomicU64,
    #[serde(skip)]
    pub(super) opus_decoded: AtomicBool,
    pub(super) opus_missing: AtomicU64,
    pub(super) opus_errors: AtomicU64,
    pub(super) startup_timeouts: AtomicU64,
    pub(super) stalls: AtomicU64,
    pub(super) padded_samples: AtomicU64,
    pub(super) rebufferings: AtomicU64,
    #[serde(skip)]
    pub(super) played: AtomicBool,
    #[serde(skip_serializing_if = "no_pcm")]
    pub(super) first_pcm_ms: AtomicU64,
}

fn no_pcm(ms: &AtomicU64) -> bool {
    ms.load(Relaxed) == 0
}

impl Stats {
    pub(super) fn playing(&self, elapsed: Duration) {
        if self.played.swap(true, Relaxed) {
            self.rebufferings.fetch_add(1, Relaxed);
        } else {
            // Keep the previous reader's measurement until its successor
            // delivers PCM. The session may still be processing Ready.
            self.first_pcm_ms
                .store((elapsed.as_millis() as u64).max(1), Relaxed);
        }
    }

    pub(super) fn timeout(&self, first: bool) {
        let count = if first {
            &self.startup_timeouts
        } else {
            &self.stalls
        };
        count.fetch_add(1, Relaxed);
    }
}
