use super::{readings::Observation, wire::Reading};
use tokio::time::Duration;

const COOLDOWN: Duration = Duration::from_secs(30);
/// Taking a bud out for less than this after a disconnection is not a request to reconnect.
const HOLD: Duration = Duration::from_secs(10);

/// Follows the buds of a disconnected pair from out of the ears to worn.
#[derive(Default)]
pub struct Wear {
    /// When both buds were first seen out of the ears, until one goes back in.
    out_since: Option<Duration>,
    /// The pair was disconnected and has not been put away or left out since.
    held: bool,
    /// The connect generation of an attempt that has not reached `reserve` yet.
    unfinished: Option<u64>,
    last_attempt: Option<Duration>,
}

impl Wear {
    pub fn disconnected(&mut self) {
        self.out_since = None;
        self.unfinished = None;
        self.held = true;
    }

    /// `Some` when a live report shows a bud going into an ear after both were out. It says
    /// whether that may connect the pair, or whether it follows a disconnection too closely.
    /// The report after an unfinished attempt also counts, if the pair is still free and
    /// `generation` is the same.
    pub fn put_on(&mut self, report: Observation<'_>, generation: Option<u64>) -> Option<bool> {
        let unfinished = self.unfinished.take();
        let Reading { worn, levels, .. } = report.reading;
        // BlueZ can replay a value from before the disconnection.
        let needs_live = self.held || *worn;
        if needs_live && !report.live {
            return None;
        }
        if !worn {
            // Buds charge only in the case, so two charging buds were put away.
            self.held &= !matches!(levels, [Some((_, true)), Some((_, true)), _]);
            self.out_since.get_or_insert(report.since_boot);
            return None;
        }
        let Some(since) = self.out_since.take() else {
            let permission = generation.filter(|_| report.reading.free);
            return (unfinished.is_some() && unfinished == permission).then_some(true);
        };
        let out = report.since_boot.saturating_sub(since);
        self.held &= out < HOLD;
        Some(!self.held)
    }

    pub fn start(&mut self, permission: Option<u64>) {
        self.unfinished = permission;
    }

    pub fn reserve(&mut self, since_boot: Duration) -> bool {
        self.unfinished = None;
        let cooling_down = self
            .last_attempt
            .is_some_and(|t| since_boot.saturating_sub(t) < COOLDOWN);
        if !cooling_down {
            self.last_attempt = Some(since_boot);
        }
        !cooling_down
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        DeleteKeys, Removal, Settings, Snapshots, Target, Worker,
        monitor::ScanState,
        notice::{History, Popup},
        readings::Publisher,
        tests::{
            BUSY, CLOSED, FREE, auto_connect_popup, cached, check_live_reports, desktop, live,
            private_bus,
        },
        wire::Reading,
    };
    use crate::bluetooth::Pair;
    use bluer::Address;
    use futures_util::FutureExt;
    use std::collections::{BTreeMap, HashSet};
    use tokio::{
        sync::watch,
        time::{Duration, Instant},
    };

    const WORN: Reading = Reading {
        lid_open: false,
        worn: true,
        ..FREE
    };
    const WORN_BUSY: Reading = Reading {
        free: false,
        ..WORN
    };
    // Outside the case a bud repeats an old lid state, which can be open.
    const WORN_LID_OPEN: Reading = Reading {
        lid_open: true,
        ..WORN
    };
    const STOWED: Reading = Reading {
        levels: [Some((50, true)), Some((90, true)), None],
        ..CLOSED
    };
    const ONE_STOWED: Reading = Reading {
        levels: [Some((50, false)), Some((90, true)), None],
        ..CLOSED
    };
    const ADDR: Address = Address([1; 6]);
    const OTHER_BUD: Address = Address([2; 6]);

    #[tokio::test]
    async fn putting_the_airpods_on_connects_within_the_same_sighting() {
        let (_daemon, bus) = private_bus().await;
        let notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        for reports in [
            // The attempt at the opening failed. Neither its cooldown nor its address counts.
            &[(0, ADDR, &FREE, true), (5, ADDR, &WORN, true)][..],
            // Repeats need the AirPods to come out again, and 30 seconds between attempts.
            &[
                (0, ADDR, &FREE, true),
                (5, ADDR, &WORN, true),
                (6, ADDR, &WORN, false),
                (20, ADDR, &FREE, false),
                (34, ADDR, &WORN, false),
                (35, ADDR, &FREE, false),
                (36, ADDR, &WORN, true),
            ],
            // The attempt replaces the one that was waiting for the pair to be free.
            &[
                (0, ADDR, &BUSY, false),
                (5, ADDR, &WORN, true),
                (6, OTHER_BUD, &FREE, false),
            ],
        ] {
            check_live_reports(&popup, reports).await;
        }
        assert_eq!(notices.len(), 3);
    }

    #[tokio::test]
    async fn a_new_sighting_and_putting_the_airpods_on_share_their_limits() {
        let (_daemon, bus) = private_bus().await;
        let notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        // Nothing arrived between the opening and the ear, so this is also a new sighting.
        let silent = [
            (0, ADDR, &FREE, true),
            (95, ADDR, &WORN, true),
            // It counts once, even after the 30 seconds between attempts.
            (130, ADDR, &WORN, false),
        ];
        check_live_reports(&popup, &silent).await;
        // A later sighting respects the address and the cooldown of the attempt when worn.
        for (seconds, addr) in [(96, OTHER_BUD), (130, ADDR)] {
            let reports = [
                (0, ADDR, &BUSY, false),
                (5, ADDR, &WORN_LID_OPEN, true),
                (seconds, addr, &WORN, false),
            ];
            check_live_reports(&popup, &reports).await;
        }
        assert_eq!(notices.len(), 6);
    }

    #[tokio::test]
    async fn airpods_put_on_for_another_device_stay_there() {
        let (_daemon, bus) = private_bus().await;
        let _notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        for later in [&WORN, &WORN_LID_OPEN] {
            for addr in [ADDR, OTHER_BUD] {
                let reports = [
                    (0, ADDR, &BUSY, false),
                    (5, ADDR, &WORN_BUSY, false),
                    (9, addr, later, false),
                ];
                check_live_reports(&popup, &reports).await;
            }
        }
    }

    #[tokio::test]
    async fn a_busy_pair_put_on_too_soon_after_a_disconnect_stays_there() {
        let (_daemon, bus) = private_bus().await;
        let _notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        let mut history = History::default();
        history.disconnected();
        let start = Instant::now();
        // The sighting at 92 s waits for the pair to be free, but the hold still applies.
        for (seconds, reading) in [
            (1, &WORN),
            (92, &BUSY),
            (96, &WORN_BUSY),
            (99, &WORN_LID_OPEN),
        ] {
            let report = live(reading, start + Duration::from_secs(seconds));
            assert!(!history.nearby(&popup, ADDR, report).await, "at {seconds}s");
        }
    }

    #[tokio::test]
    async fn an_interrupted_notice_leaves_no_attempt_for_a_busy_pair_put_on() {
        let (_daemon, bus) = private_bus().await;
        let _notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        let start = Instant::now();
        let report = |reading, seconds| live(reading, start + Duration::from_secs(seconds));
        let mut history = History::default();
        assert!(!history.nearby(&popup, ADDR, report(&BUSY, 0)).await);
        // A settings change restarts the monitor while the notice waits for the desktop.
        let notice = history.nearby(&popup, ADDR, report(&WORN_BUSY, 95));
        assert!(notice.now_or_never().is_none());
        let free = report(&WORN_LID_OPEN, 97);
        assert!(!history.nearby(&popup, ADDR, free).await);
    }

    #[tokio::test]
    async fn an_interrupted_notice_leaves_the_attempt_to_the_next_report() {
        let (_daemon, bus) = private_bus().await;
        let _notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        let start = Instant::now();
        let report = |reading, seconds| live(reading, start + Duration::from_secs(seconds));
        let again = Popup {
            // Auto-connect was turned off and on again.
            connect_generation: Some(2),
            ..auto_connect_popup(&bus)
        };
        for (later, reports) in [
            // The next report decides, once.
            (&popup, [(97, ADDR, &WORN, true), (140, ADDR, &WORN, false)]),
            (
                &popup,
                [(97, ADDR, &WORN_BUSY, false), (140, ADDR, &WORN, false)],
            ),
            (
                &again,
                [(97, ADDR, &WORN, false), (140, ADDR, &WORN, false)],
            ),
            // A new sighting does not depend on it.
            (
                &popup,
                [
                    (190, OTHER_BUD, &WORN_BUSY, false),
                    (191, OTHER_BUD, &WORN_LID_OPEN, true),
                ],
            ),
            (
                &again,
                [(190, OTHER_BUD, &WORN, true), (191, ADDR, &WORN, false)],
            ),
        ] {
            let mut history = History::default();
            assert!(history.nearby(&popup, ADDR, report(&FREE, 0)).await);
            let notice = history.nearby(&popup, ADDR, report(&WORN, 95));
            assert!(notice.now_or_never().is_none());
            for (seconds, addr, reading, expected) in reports {
                let report = report(reading, seconds);
                assert_eq!(history.nearby(later, addr, report).await, expected);
            }
        }
    }

    #[tokio::test]
    async fn airpods_disconnected_while_worn_stay_so_until_they_are_put_away() {
        let (_daemon, bus) = private_bus().await;
        let notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        for (reports, sightings) in [
            (&[(1, &WORN, false), (60, &WORN_LID_OPEN, false)][..], 0),
            // Taking them out for a moment is not a request to reconnect.
            (
                &[(1, &CLOSED, false), (10, &WORN, false), (30, &WORN, false)],
                0,
            ),
            // The same goes for the only one in use, with the other in the case.
            (&[(1, &ONE_STOWED, false), (3, &WORN, false)], 0),
            // Ten seconds end the hold for good.
            (
                &[
                    (1, &CLOSED, false),
                    (11, &WORN, true),
                    (50, &CLOSED, false),
                    (54, &WORN, true),
                ],
                0,
            ),
            (
                &[(1, &STOWED, false), (3, &FREE, false), (5, &WORN, true)],
                0,
            ),
            // After 90 silent seconds they were out of range. Coming back still connects.
            (&[(1, &WORN, false), (92, &WORN, true)], 1),
        ] {
            let shown = notices.len();
            let mut history = History::default();
            history.disconnected();
            let start = Instant::now();
            for &(seconds, reading, expected) in reports {
                let report = live(reading, start + Duration::from_secs(seconds));
                assert_eq!(
                    history.nearby(&popup, ADDR, report).await,
                    expected,
                    "at {seconds}s"
                );
            }
            assert_eq!(notices.len() - shown, sightings);
        }
    }

    /// Whether the pair is connected, and its disconnection count. `None` has no pair.
    fn settings(pair: Option<(bool, u64)>) -> Settings {
        let mut settings = Settings::default();
        if let Some((connected, disconnects)) = pair {
            let mut pair = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
            pair.connected = connected;
            let target = Target {
                pair,
                disconnects,
                enrollment: 1,
                connect_generation: Some(1),
                lid_popup: false,
            };
            settings.targets.insert(ADDR, target);
        }
        settings
    }

    #[tokio::test]
    async fn a_connection_the_worker_missed_still_holds_the_airpods() {
        let (_daemon, bus) = private_bus().await;
        let _notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        let now = Instant::now();
        // What the worker sees, in order.
        for (first, later, expected) in [
            (Some((false, 0)), &[Some((false, 0))][..], true),
            (Some((false, 0)), &[Some((false, 1))], false),
            // The pair appeared, connected and disconnected.
            (None, &[Some((false, 1))], false),
            // A BlueZ restart removes the pair for a moment and resets the count.
            (Some((true, 0)), &[Some((false, 0))], false),
            (Some((true, 0)), &[None, Some((false, 0))], false),
            (Some((false, 1)), &[Some((false, 0))], true),
        ] {
            let mut histories = BTreeMap::from([(ADDR, History::default())]);
            let history = histories.get_mut(&ADDR).unwrap();
            assert!(history.nearby(&popup, ADDR, live(&FREE, now)).await);
            let mut active = settings(first);
            for &next in later {
                active.transition(settings(next), &mut histories);
            }
            let worn = live(&WORN, now + Duration::from_secs(15));
            let history = histories.get_mut(&ADDR).unwrap();
            let connects = history.nearby(&popup, ADDR, worn).await;
            assert_eq!(connects, expected, "{first:?} to {later:?}");
        }
    }

    #[tokio::test]
    async fn removing_keys_keeps_only_a_disconnection_after_opting_in_again() {
        let (_daemon, bus) = private_bus().await;
        let _notices = desktop(&bus).await;
        for (latest, held) in [(None, false), (Some((false, 1)), true)] {
            let (_settings, current) = watch::channel(settings(latest));
            let sender = watch::channel(Snapshots::new()).0;
            // No key is loaded, so the worker never scans.
            let mut worker = Worker {
                bus: bus.clone(),
                publisher: Publisher { current, sender },
                loaded: BTreeMap::new(),
                waiting: HashSet::new(),
            };
            let mut scan = ScanState::default();
            scan.history.entry(ADDR).or_default();
            let request = DeleteKeys {
                addr: ADDR,
                language: 1,
                result: watch::channel(Removal::Pending).0,
            };
            let mut active = settings(Some((true, 0)));
            worker
                .remove_while_scanning(request, &mut active, &mut scan)
                .await;
            assert_eq!(scan.history.contains_key(&ADDR), held);
        }
    }

    #[tokio::test]
    async fn putting_the_airpods_on_needs_permission_and_a_live_report() {
        let (_daemon, bus) = private_bus().await;
        let _notices = desktop(&bus).await;
        let popup = auto_connect_popup(&bus);
        let blocked = Popup {
            connect_generation: None,
            ..popup
        };
        let now = Instant::now();
        let mut history = History::default();
        for (popup, report, expected) in [
            (&blocked, live(&FREE, now), false),
            // Going on while another pair is in use does not count once that pair is gone.
            (&blocked, live(&WORN, now), false),
            (&popup, live(&WORN, now), false),
            (&popup, live(&CLOSED, now), false),
            // BlueZ can replay an old value after a monitor restart.
            (&popup, cached(&WORN, now), false),
            (&popup, live(&WORN, now), true),
        ] {
            assert_eq!(history.nearby(popup, ADDR, report).await, expected);
        }
        // After 90 silent seconds the old value starts a sighting, but its address was tried.
        // It neither counts as going on nor ends the hold after a disconnection.
        let later = now + Duration::from_secs(95);
        for (held, replay, expected) in [(false, &WORN, true), (true, &STOWED, false)] {
            let mut history = History::default();
            assert!(history.nearby(&popup, ADDR, live(&FREE, now)).await);
            if held {
                history.disconnected();
            }
            let replay = cached(replay, later);
            assert!(!history.nearby(&popup, ADDR, replay).await);
            let worn = live(&WORN, later + Duration::from_secs(1));
            assert_eq!(history.nearby(&popup, ADDR, worn).await, expected);
        }
    }
}
