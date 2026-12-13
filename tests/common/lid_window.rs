use super::{Reading, Snapshot};

fn opening_after_repeat(gap: u64) -> Option<u64> {
    let closed = Reading {
        levels: [None; 3],
        free: false,
        lid_open: false,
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
