//! A timeout may reconnect an enrolled pair while it is still worn.
use super::readings::Observation;
use bluer::Address;
use tokio::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Loss {
    pub pair: Address,
    pub generation: u64,
    pub at: Duration,
    pub notify: bool,
}

struct Confirmation {
    source: Address,
    observed_at: Instant,
    since_boot: Duration,
}

#[derive(Default)]
pub(super) struct Recovery {
    loss: Option<Loss>,
    confirmed: Option<Confirmation>,
    notified: bool,
    attempts: usize,
    last: Duration,
}

const DELAYS: [u64; 3] = [8, 16, 30];
const WINDOW: Duration = Duration::from_secs(90);

impl Recovery {
    pub fn monitor(&mut self, loss: Option<Loss>) {
        // A new scan needs its own live confirmation, even after a short sleep.
        self.confirmed = None;
        if self.loss != loss {
            *self = Self {
                loss,
                ..Self::default()
            };
        }
    }

    /// Return true for the first live confirmation, to announce the dropped connection.
    pub fn observe(&mut self, pair: Address, report: Observation<'_>) -> bool {
        let Some(loss) = self.loss.filter(|loss| pair == loss.pair) else {
            return false;
        };
        if report.since_boot >= loss.at + WINDOW || !self.can_confirm(report) {
            return false;
        }
        self.confirmed = Some(Confirmation {
            source: report.reading.source.0,
            observed_at: report.observed_at,
            since_boot: report.since_boot,
        });
        loss.notify && !std::mem::replace(&mut self.notified, true)
    }

    fn can_confirm(&mut self, report: Observation<'_>) -> bool {
        // A newly discovered bud can contradict live evidence from the other bud.
        // Its cached data can revoke a confirmation but cannot grant one.
        if !report.live && self.confirmed.is_none() {
            return false;
        }
        if !report.reading.worn || !report.reading.free {
            self.attempts = DELAYS.len();
        }
        report.live && self.attempts < DELAYS.len()
    }

    pub fn cancel(&mut self, pair: Address) {
        if self.loss.is_some_and(|loss| loss.pair == pair) {
            self.attempts = DELAYS.len();
        }
    }

    pub fn lost(&mut self, source: Address) {
        self.confirmed.take_if(|seen| seen.source == source);
    }

    pub async fn wait(&self) {
        match self.due() {
            Some(at) => tokio::time::sleep(at.saturating_sub(super::readings::since_boot())).await,
            None => std::future::pending().await,
        }
    }

    fn due(&self) -> Option<Duration> {
        self.confirmed.as_ref()?;
        let loss = self.loss?;
        let delay = Duration::from_secs(*DELAYS.get(self.attempts)?);
        let at = self.last.max(loss.at) + delay;
        (at < loss.at + WINDOW).then_some(at)
    }

    pub fn take(&mut self, now: Duration) -> Option<Address> {
        if now < self.due()? {
            return None;
        }
        let loss = self.loss?;
        // The timer can win the race with logind on resume. Only boottime
        // advances during suspend. Allow for scheduling between the two reads.
        let seen = self.confirmed.as_ref()?;
        let elapsed = now.saturating_sub(seen.since_boot);
        let slept = elapsed > seen.observed_at.elapsed() + Duration::from_secs(1);
        if slept || now >= loss.at + WINDOW {
            self.confirmed = None;
            return None;
        }
        self.attempts += 1;
        self.last = now;
        Some(loss.pair)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proximity::{tests::FREE, wire::Reading};
    const PAIR: Address = Address([1; 6]);
    const WORN: Reading = Reading { worn: true, ..FREE };
    const LOSS: Loss = Loss {
        pair: PAIR,
        generation: 1,
        at: Duration::ZERO,
        notify: true,
    };

    #[test]
    fn a_cached_conflict_on_a_second_bud_revokes_live_confirmation() {
        let mut recovery = Recovery::default();
        recovery.monitor(Some(LOSS));
        let report = Observation {
            since_boot: Duration::from_secs(2),
            ..Observation::new(&WORN, true)
        };
        let other = Reading {
            source: (Address([3; 6]), 2),
            free: false,
            ..WORN
        };
        let busy = Observation {
            live: false,
            reading: &other,
            ..report
        };
        assert!(!recovery.observe(PAIR, busy));
        assert!(recovery.observe(PAIR, report));
        assert!(!recovery.observe(PAIR, busy));
        assert_eq!(recovery.due(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn suspend_invalidates_a_confirmation_even_before_the_wake_signal() {
        let mut recovery = Recovery::default();
        recovery.monitor(Some(LOSS));
        let mut report = Observation::new(&WORN, true);
        report.since_boot = Duration::from_secs(2);
        assert!(recovery.observe(PAIR, report));
        tokio::time::advance(Duration::from_secs(6)).await;
        assert_eq!(recovery.take(Duration::from_secs(48)), None);
        assert_eq!(recovery.due(), None);
        report.since_boot = Duration::from_secs(49);
        report.observed_at = tokio::time::Instant::now();
        assert!(!recovery.observe(PAIR, report));
        assert_eq!(recovery.take(report.since_boot), Some(PAIR));
    }

    #[tokio::test(start_paused = true)]
    async fn a_live_worn_pair_can_reconnect_three_times_after_a_timeout() {
        let mut recovery = Recovery::default();
        recovery.monitor(Some(LOSS));
        assert_eq!(recovery.due(), None);
        let mut report = Observation::new(&WORN, false);
        report.since_boot = Duration::from_secs(2);
        assert!(!recovery.observe(PAIR, report));
        assert_eq!(recovery.due(), None);
        report.live = true;
        assert!(!recovery.observe(Address([2; 6]), report));
        assert!(
            recovery.observe(PAIR, report),
            "notify once after a live worn reading"
        );
        assert!(!recovery.observe(PAIR, report));
        let mut previous = report.since_boot;
        for second in [8, 24, 54] {
            let at = Duration::from_secs(second);
            tokio::time::advance(at - previous).await;
            previous = at;
            assert_eq!(recovery.due(), Some(at));
            assert_eq!(recovery.take(at - Duration::from_millis(1)), None);
            assert_eq!(recovery.take(at), Some(PAIR));
        }
        assert_eq!(recovery.due(), None);
        assert_eq!(recovery.take(Duration::from_secs(70)), None);
    }

    #[test]
    fn a_busy_or_removed_pair_ends_recovery_even_after_a_rescan() {
        for reading in [
            &FREE,
            &Reading {
                free: false,
                ..WORN
            },
        ] {
            let mut recovery = Recovery::default();
            recovery.monitor(Some(LOSS));
            let report = Observation {
                since_boot: Duration::from_secs(2),
                ..Observation::new(&WORN, true)
            };
            assert!(recovery.observe(PAIR, report));
            assert!(!recovery.observe(PAIR, Observation { reading, ..report }));
            recovery.monitor(Some(LOSS));
            assert!(!recovery.observe(PAIR, report));
            assert_eq!(recovery.take(Duration::from_secs(8)), None);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_lost_advertiser_or_restart_requires_fresh_evidence_and_keeps_the_budget() {
        let mut recovery = Recovery::default();
        recovery.monitor(Some(LOSS));
        let report = Observation {
            since_boot: Duration::from_secs(2),
            ..Observation::new(&WORN, true)
        };
        assert!(recovery.observe(PAIR, report));
        recovery.lost(Address([2; 6]));
        assert_eq!(recovery.due(), Some(Duration::from_secs(8)));
        recovery.lost(WORN.source.0);
        assert_eq!(recovery.due(), None);
        assert!(!recovery.observe(PAIR, report));
        tokio::time::advance(Duration::from_secs(7)).await;
        assert_eq!(recovery.take(Duration::from_secs(9)), Some(PAIR));
        recovery.monitor(Some(LOSS));
        assert_eq!(recovery.due(), None);
        assert!(!recovery.observe(PAIR, report));
        assert_eq!(recovery.due(), Some(Duration::from_secs(25)));
        tokio::time::advance(Duration::from_secs(81)).await;
        assert_eq!(recovery.take(Duration::from_secs(90)), None);
        assert_eq!(recovery.due(), None);
    }
}
