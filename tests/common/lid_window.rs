use super::{Reading, Snapshot};

fn opening_after_repeat(gap: u64) -> Option<u64> {
    let closed = Reading {
        levels: [None; 3],
        free: false,
        lid_open: false,
        worn: false,
        source: (bluer::Address::any(), 0),
    };
    let mut previous = Snapshot::new(&closed);
    let first = previous.seen_at;
    let mut repeat = previous.clone();
    repeat.seen_at = first + 8_000;
    assert!(!repeat.observe(&mut previous, true));
    assert_eq!(previous.seen_at, first);

    let mut open = repeat;
    open.lid_open = true;
    open.seen_at += gap;
    assert!(open.observe(&mut previous, true));
    open.opened_at.map(|time| time - first)
}

#[test]
fn repeated_closed_reading_extends_the_lid_window_without_a_widget_update() {
    assert_eq!(opening_after_repeat(86_000), Some(94_000));
    assert_eq!(opening_after_repeat(89_999), Some(97_999));
    assert_eq!(opening_after_repeat(90_000), None);
}

#[test]
fn a_bud_outside_the_case_cannot_reopen_a_closed_lid() {
    let (sender, snapshots) = tokio::sync::watch::channel(super::Snapshots::new());
    let (out, inside) = (bluer::Address([1; 6]), bluer::Address([2; 6]));
    let mut level = 0;
    let mut opened = |advertiser, lid_open, openings| {
        level += 1;
        let reading = Reading {
            levels: [Some((level, false)), None, None],
            free: false,
            lid_open,
            worn: false,
            source: (advertiser, openings),
        };
        super::record(
            &sender,
            "pair",
            super::Observation::new(&reading, true),
            true,
        );
        snapshots.borrow()["pair"].opened_at.is_some()
    };
    assert!(!opened(out, false, 0));
    assert!(!opened(inside, false, 0));
    assert!(opened(out, true, 1));
    assert!(opened(inside, true, 1));
    // One bud leaves the case. Only the other one can tell that the lid closed.
    assert!(!opened(inside, false, 1));
    assert!(!opened(out, true, 1), "A stale lid state opened the case");
    assert!(!opened(out, true, 1));
    assert!(opened(inside, true, 2));
    assert!(!opened(inside, false, 2));
    // The first bud is back. Its closed report was missed, but its count moved on.
    assert!(opened(out, true, 3));
    assert!(!opened(out, false, 3));
    assert!(opened(out, true, 4));
}
