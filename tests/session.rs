use plasmapods::{Alerts, Session};

const ANC: &[u8] = &[4, 0, 4, 0, 9, 0, 13, 2, 0, 0, 0];
const TRANSPARENT: &[u8] = &[4, 0, 4, 0, 9, 0, 13, 3, 0, 0, 0];

#[test]
fn sync_requires_valid_data_and_reconnect_starts_empty() {
    let mut session = Session::new("sync", false);
    assert!(session.report(&ANC[..7]).is_none());
    assert_eq!(session.status, "sync");
    assert!(session.expire().is_err());
    assert!(session.report(ANC).unwrap().connected);
    assert_eq!(session.status, "ready");
    assert!(!session.report(TRANSPARENT).unwrap().connected);
    session = Session::new("sync", false);
    assert!(session.device.settings.is_empty());
    assert!(session.report(TRANSPARENT).unwrap().connected);
}

#[test]
fn mode_reports_override_requests_and_other_frames_do_not_confirm_them() {
    let mut session = Session::new("sync", false);
    session.report(ANC);
    assert!(!session.needs_mode(2));
    assert!(session.needs_mode(4));
    session.sent("mode", 4);
    session.report(&[4, 0, 4, 0, 6, 0, 0, 0]);
    assert_eq!(session.pending_mode(), Some(4));
    session.report(TRANSPARENT);
    assert_eq!(session.device.settings["mode"], 3);
    assert_eq!(session.pending_mode(), None);
    assert!(session.error.contains("different"));
    session.sent("mode", 2);
    session.report(ANC);
    assert_eq!(session.pending_mode(), None);
    assert!(session.error.is_empty());
    session.sent("mode", 4);
    session.expire_edits(session.edit_deadline().unwrap());
    assert!(session.error.contains("did not confirm"));
    assert_eq!(session.pending_mode(), None);
    session.report(TRANSPARENT);
    assert!(session.error.is_empty());
}

#[test]
fn pause_only_on_removal_when_enabled() {
    let mut session = Session::new("sync", true);
    let both = &[4, 0, 4, 0, 6, 0, 0, 0];
    let one = &[4, 0, 4, 0, 6, 0, 0, 1];
    assert!(!session.report(one).unwrap().pause);
    assert!(!session.report(both).unwrap().pause);
    assert!(session.report(one).unwrap().pause);
    assert!(!session.report(one).unwrap().pause);
    session.pause = false;
    session.report(both);
    assert!(!session.report(one).unwrap().pause);
}

#[test]
fn low_charge_warns_once_per_threshold_and_ignores_charging_or_missing_parts() {
    let mut session = Session::new("ready", false);
    let mut alerts = Alerts::default();
    let mut sample = |id, level, status| {
        let frame = [4, 0, 4, 0, 4, 0, 1, id, 1, level, status, 0];
        session.report(&frame).unwrap();
        alerts.update(&session.device)
    };
    assert_eq!(sample(8, 8, 2), None);
    assert_eq!(sample(4, 12, 1), None);
    assert_eq!(sample(2, 20, 2), Some(20));
    assert_eq!(sample(2, 255, 4), None);
    assert_eq!(sample(2, 19, 2), None);
    assert_eq!(sample(2, 9, 2), Some(9));
    assert_eq!(sample(2, 11, 2), None);
    assert_eq!(sample(2, 10, 2), None);
    assert_eq!(sample(2, 77, 1), None);
    assert_eq!(sample(2, 18, 2), Some(18));
    assert_eq!(sample(2, 6, 2), Some(6));
    assert_eq!(sample(2, 5, 2), Some(5));
    // The level has to climb clear of 5% before that warning can repeat.
    assert_eq!(sample(2, 8, 2), None);
    assert_eq!(sample(2, 5, 2), None);
    assert_eq!(sample(2, 9, 2), None);
    assert_eq!(sample(2, 4, 2), Some(4));
    // One report that crosses every threshold warns once.
    assert_eq!(sample(2, 77, 1), None);
    assert_eq!(sample(2, 3, 2), Some(3));
    assert_eq!(sample(2, 2, 2), None);
}

#[test]
fn partial_report_only_warns_for_fresh_earbud_readings() {
    let mut session = Session::new("ready", false);
    let left = [4, 0, 4, 0, 4, 0, 1, 4, 1, 9, 2, 0];
    let case = [4, 0, 4, 0, 4, 0, 1, 8, 1, 55, 2, 0];
    let right = [4, 0, 4, 0, 4, 0, 1, 2, 1, 19, 2, 0];
    session.report(&left).unwrap();
    // Alerts start after the left level is already cached.
    let mut alerts = Alerts::default();
    session.report(&case).unwrap();
    assert_eq!(session.device.reported, [false, false, true]);
    assert_eq!(alerts.update(&session.device), None);
    assert_eq!(session.device.levels, [Some(9), None, Some(55)]);
    for (frame, notice) in [(&right, Some(19)), (&left, Some(9)), (&left, None)] {
        session.report(frame).unwrap();
        assert_eq!(alerts.update(&session.device), notice);
    }
}
