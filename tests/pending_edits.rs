//! Pending edits through the session interface: writes, AACP readings and expiry in,
//! the published state out. See ADR-0002.
use plasmapods::{Device, Model, Session};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn session() -> Session {
    let mut session = Session::new("ready", false);
    session.device = Device {
        model: Model::lookup("A3048"),
        ..Default::default()
    };
    session
}

fn press(value: u8) -> [u8; 11] {
    [4, 0, 4, 0, 9, 0, 0x17, value, 0, 0, 0]
}

fn published(session: &Session) -> Value {
    serde_json::to_value(session).unwrap()["device"]["pendingEdits"].clone()
}

#[test]
fn the_microphone_side_waits_for_its_reading() {
    let mut session = session();
    let left = [4, 0, 4, 0, 9, 0, 0x01, 2, 0, 0, 0];
    assert_eq!(session.device.command("microphone", 2), Some(left));
    session.sent("microphone", 2);
    assert_eq!(
        published(&session),
        json!({"microphone": {"value": 2, "state": "sent"}})
    );
    session.report(&left).unwrap();
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["microphone"], 2);
}

#[test]
fn a_matching_reading_confirms_the_edit() {
    let mut session = session();
    session.sent("press", 2);
    assert_eq!(
        published(&session),
        json!({"press": {"value": 2, "state": "sent"}})
    );
    session.report(&press(2));
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["press"], 2);
}

#[test]
fn a_late_reading_for_an_earlier_write_keeps_the_later_one_pending() {
    let mut session = session();
    session.report(&press(0));
    // A quick reversal 0 → 2 → 0: the AirPods answer 2 late, then 0.
    session.sent("press", 2);
    session.sent("press", 0);
    session.report(&press(2));
    assert_eq!(
        published(&session),
        json!({"press": {"value": 0, "state": "sent"}})
    );
    assert_eq!(
        serde_json::to_value(&session).unwrap()["device"]["sent"],
        json!({"press": 0})
    );
    session.report(&press(0));
    assert_eq!(published(&session), json!({}));
}

#[test]
fn an_earlier_enable_cannot_unlock_anc_with_one_airpod() {
    for expired in [false, true] {
        let mut session = session();
        session.report(&[4, 0, 4, 0, 6, 0, 0, 1]).unwrap();
        session.sent("one", 1);
        session.sent("one", 0);
        if expired {
            session.expire_edits(after(4));
        }
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x1b, 1, 0, 0, 0])
            .unwrap();
        assert_eq!(published(&session)["one"]["value"], 0);
        assert_eq!(session.device.available_modes(), [3]);
        assert!(session.device.command("mode", 2).is_none());
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x1b, 2, 0, 0, 0])
            .unwrap();
        assert_eq!(published(&session), json!({}));
    }
}

#[test]
fn an_unanswered_permission_works_until_the_airpods_refuse_it() {
    for expired in [false, true] {
        let mut session = session();
        session.report(&[4, 0, 4, 0, 6, 0, 0, 1]).unwrap();
        assert_eq!(session.device.available_modes(), [3]);
        session.sent("one", 1);
        session.sent("allowOff", 1);
        if expired {
            session.expire_edits(after(4));
        }
        assert_eq!(session.device.available_modes(), [3, 2, 4, 1]);
        assert_eq!(session.device.cycle_mask() & 1, 1);
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x1b, 2, 0, 0, 0])
            .unwrap();
        session.report(&OFF_BLOCKED).unwrap();
        assert_eq!(session.device.available_modes(), [3]);
    }
}

#[test]
fn a_late_enable_reading_cannot_unlock_off_after_an_expired_disable() {
    let mut session = session();
    session.sent("allowOff", 1);
    session.sent("allowOff", 0);
    session.expire_edits(after(4));
    session.report(&OFF_ALLOWED).unwrap();
    assert_eq!(published(&session)["allowOff"]["value"], 0);
    assert!(!session.device.available_modes().contains(&1));
}

#[test]
fn a_refusal_after_a_retry_is_not_taken_for_an_earlier_disable() {
    let mut session = session();
    // Known from an earlier control session, so no write is outstanding in this one.
    session.device.pending_edits.keep("allowOff", 0);
    session.sent("allowOff", 1);
    session.report(&OFF_BLOCKED).unwrap();
    assert_eq!(published(&session), json!({}));
    assert!(!session.device.available_modes().contains(&1));
}

const OFF_ALLOWED: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0];
const OFF_BLOCKED: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x34, 2, 0, 0, 0];

#[test]
fn a_reading_overrides_an_allow_off_retry_after_expiry() {
    let mut session = session();
    session.sent("allowOff", 0);
    session.expire_edits(after(4));
    session.sent("allowOff", 0);
    session.report(&OFF_ALLOWED).unwrap();
    session.expire_edits(after(4));
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["allowOff"], 1);
}

#[test]
fn a_blocked_reading_settles_allow_off_retries_and_reversals() {
    for (case, writes) in [
        ("confirmed retry", [0, 0]),
        ("rejected retry", [1, 1]),
        ("confirmed reversal", [1, 0]),
    ] {
        let mut session = session();
        for value in writes {
            session.sent("allowOff", value);
        }
        session.report(&OFF_BLOCKED).unwrap();
        let device = &serde_json::to_value(&session).unwrap()["device"];
        assert_eq!(device["settings"]["allowOff"], 0, "{case}");
        assert_eq!(device["pendingEdits"], json!({}), "{case}");
        assert_eq!(device["sent"], json!({}), "{case}");
    }
}

#[test]
fn an_enable_after_an_expired_disable_makes_off_available() {
    let mut session = session();
    session.sent("allowOff", 0);
    session.expire_edits(after(4));
    assert!(!session.device.available_modes().contains(&1));
    session.sent("allowOff", 1);
    assert!(session.device.available_modes().contains(&1));
    assert_eq!(session.device.cycle_mask() & 1, 1);
    session.report(&OFF_ALLOWED).unwrap();
    assert_eq!(published(&session), json!({}));
    assert!(session.device.available_modes().contains(&1));
}

#[test]
fn a_repeated_earlier_reading_after_a_reversal_is_displayed() {
    let mut session = session();
    session.report(&press(0));
    session.sent("press", 2);
    session.sent("press", 0);
    session.report(&press(2));
    // The AirPods report 2 again after the reversal was answered: they use 2.
    session.report(&press(2));
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["press"], 2);
}

#[test]
fn readings_answer_writes_in_order() {
    let mut session = session();
    session.sent("press", 1);
    session.sent("press", 2);
    session.sent("press", 0);
    // The second reading answers the second write and everything before it.
    session.report(&press(2));
    assert_eq!(
        published(&session),
        json!({"press": {"value": 0, "state": "sent"}})
    );
    // A late reading for the first write no longer matches an unanswered one.
    session.report(&press(1));
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["press"], 1);
}

#[test]
fn a_reading_matching_no_write_answers_them_all() {
    let mut session = session();
    session.sent("press", 1);
    session.sent("press", 2);
    // A rejection or a rounded value: the AirPods use something else.
    session.report(&press(0));
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["press"], 0);
}

#[test]
fn the_latest_write_confirms_earlier_duplicates() {
    let mut session = session();
    session.sent("press", 2);
    session.sent("press", 1);
    session.sent("press", 2);
    session.report(&press(2));
    assert_eq!(published(&session), json!({}));
}

#[test]
fn a_repeated_reading_confirms_a_write_of_the_current_value() {
    let mut session = session();
    session.report(&press(0));
    session.sent("press", 0);
    session.report(&press(0));
    assert_eq!(published(&session), json!({}));
}

fn after(seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(seconds)
}

#[test]
fn an_edit_without_a_reading_becomes_unconfirmed_after_four_seconds() {
    let mut session = session();
    session.report(&press(0));
    session.sent("press", 2);
    session.expire_edits(after(3));
    assert_eq!(
        published(&session),
        json!({"press": {"value": 2, "state": "sent"}})
    );
    assert!(session.edit_deadline().is_some_and(|at| at <= after(4)));
    session.expire_edits(after(4));
    // The explicit choice stays displayed: a missing reading is not a rejection.
    assert_eq!(
        published(&session),
        json!({"press": {"value": 2, "state": "unconfirmed"}})
    );
    assert_eq!(session.edit_deadline(), None);
    // Any later reading replaces it.
    session.report(&press(0));
    assert_eq!(published(&session), json!({}));
}

#[test]
fn a_newer_write_restarts_the_wait() {
    let mut session = session();
    session.sent("press", 2);
    let first = session.edit_deadline().unwrap();
    session.expire_edits(first);
    session.sent("press", 1);
    let second = session.edit_deadline().unwrap();
    assert!(second > first);
    session.expire_edits(first);
    assert_eq!(
        published(&session),
        json!({"press": {"value": 1, "state": "sent"}})
    );
    // A late reading for the unconfirmed write keeps the newer one pending.
    session.report(&press(2));
    session.expire_edits(second - Duration::from_nanos(1));
    assert_eq!(
        published(&session),
        json!({"press": {"value": 1, "state": "sent"}})
    );
    session.expire_edits(second);
    assert_eq!(
        published(&session),
        json!({"press": {"value": 1, "state": "unconfirmed"}})
    );
}

#[test]
fn each_setting_waits_for_its_own_reading() {
    let mut session = session();
    session.sent("press", 2);
    session.sent("hold", 1);
    session.report(&press(2));
    assert_eq!(
        published(&session),
        json!({"hold": {"value": 1, "state": "sent"}})
    );
}

#[test]
fn two_call_reversals_can_receive_the_same_reading_three_times() {
    let mut session = session();
    let end_call = [4, 0, 4, 0, 9, 0, 0x24, 0, 2, 0, 0];
    for choice in [1, 0, 1, 0] {
        session.sent("calls", choice);
    }
    // Each of the first two readings answers one earlier choice of End call.
    for _ in 0..2 {
        session.report(&end_call);
        assert_eq!(
            published(&session),
            json!({"calls": {"value": 0, "state": "sent"}})
        );
    }
    session.report(&end_call);
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["calls"], 1);
}

#[test]
fn a_repeated_reading_replaces_the_later_choice_even_if_wait_skips_both_writes() {
    let mut session = session();
    session.sent("press", 1);
    session.sent("press", 2);
    session.report(&press(1));
    session.report(&press(1));
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["press"], 1);
}

#[test]
fn pro_two_swipe_readings_confirm_the_latest_choice_for_both_widget_versions() {
    for (byte, choice) in [(1, 2), (2, 3)] {
        let mut session = session();
        session.device.model = Model::lookup("A3047");
        session.sent("swipeInterval", choice - 1);
        session.sent("swipeInterval", choice);
        session.report(&[4, 0, 4, 0, 9, 0, 0x23, byte, 0, 0, 0]);
        let device = &serde_json::to_value(&session).unwrap()["device"];
        assert_eq!(device["settings"]["swipeInterval"], choice);
        assert_eq!(device["pendingEdits"], json!({}));
        assert_eq!(device["sent"], json!({}));
    }
}

#[test]
fn out_of_range_swipe_interval_does_not_settle_a_pro_two_choice() {
    let mut session = session();
    session.report(&[4, 0, 4, 0, 9, 0, 0x23, 1, 0, 0, 0]);
    session.sent("swipeInterval", 3);
    assert!(
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x23, 3, 0, 0, 0])
            .is_none()
    );
    assert_eq!(session.device.settings["swipeInterval"], 2);
    assert_eq!(published(&session)["swipeInterval"]["value"], 3);
}

#[test]
fn zero_swipe_interval_confirms_standard_for_both_widget_versions() {
    let mut session = session();
    session.device.model = Model::lookup("A3063");
    session.report(&[4, 0, 4, 0, 9, 0, 0x23, 3, 0, 0, 0]);
    session.sent("swipeInterval", 1);
    session.report(&[4, 0, 4, 0, 9, 0, 0x23, 0, 0, 0, 0]);
    let device = &serde_json::to_value(&session).unwrap()["device"];
    assert_eq!(device["settings"]["swipeInterval"], 1);
    assert_eq!(device["pendingEdits"], json!({}));
    assert_eq!(device["sent"], json!({}));
}

#[test]
fn a_late_swipe_reading_keeps_the_newer_interval_pending() {
    for (number, earlier, byte) in [("A3048", 1, 0), ("A3047", 2, 1), ("A3063", 1, 0)] {
        let mut session = session();
        session.device.model = Model::lookup(number);
        session.sent("swipeInterval", earlier);
        session.sent("swipeInterval", 3);
        session.report(&[4, 0, 4, 0, 9, 0, 0x23, byte, 0, 0, 0]);
        assert_eq!(session.device.settings["swipeInterval"], earlier);
        assert_eq!(published(&session)["swipeInterval"]["value"], 3);
    }
}

#[test]
fn slider_readings_confirm_level_and_replace_a_rounded_chime() {
    let mut session = session();
    session.sent("level", 49);
    session.sent("level", 48);
    session.sent("chime", 61);
    session.report(&[4, 0, 4, 0, 9, 0, 0x2e, 49, 0, 0, 0]);
    session.report(&[4, 0, 4, 0, 9, 0, 0x1f, 60, 0x50, 0, 0]);
    assert_eq!(session.device.settings["chime"], 60);
    assert_eq!(
        published(&session),
        json!({"level": {"value": 48, "state": "sent"}})
    );
    session.report(&[4, 0, 4, 0, 9, 0, 0x2e, 48, 0, 0, 0]);
    assert_eq!(published(&session), json!({}));
    assert_eq!(session.device.settings["level"], 48);
}

fn mode(value: u8) -> [u8; 11] {
    [4, 0, 4, 0, 9, 0, 0x0d, value, 0, 0, 0]
}

#[test]
fn listening_mode_readings_settle_the_edit() {
    for (reading, error) in [(2, ""), (3, "AirPods selected a different listening mode")] {
        let mut session = session();
        session.sent("mode", 2);
        session.report(&press(1));
        assert_eq!(
            published(&session),
            json!({"mode": {"value": 2, "state": "sent"}})
        );
        session.report(&mode(reading));
        assert_eq!(published(&session), json!({}));
        assert_eq!(session.error, error);
        assert_eq!(session.device.settings["mode"], reading);
        assert_eq!(session.edit_deadline(), None);
    }
}

#[test]
fn listening_mode_expiry_releases_the_guard_until_a_late_reading() {
    let mut session = session();
    session.sent("mode", 3);
    session.expire_edits(after(3));
    assert!(session.error.is_empty());
    session.expire_edits(after(4));
    assert_eq!(
        published(&session),
        json!({"mode": {"value": 3, "state": "unconfirmed"}})
    );
    assert_eq!(session.error, "AirPods did not confirm the listening mode");
    session.report(&mode(2));
    assert_eq!(published(&session), json!({}));
    assert!(session.error.is_empty());
}

#[test]
fn older_widgets_keep_unanswered_controls_but_only_block_a_sent_mode() {
    let mut session = session();
    session.sent("press", 0);
    session.sent("mode", 3);
    let snapshot = serde_json::to_value(&session).unwrap();
    assert_eq!(snapshot["device"]["sent"], json!({"press": 0}));
    assert_eq!(snapshot["pending"], 3);

    session.expire_edits(after(4));
    let snapshot = serde_json::to_value(&session).unwrap();
    assert_eq!(snapshot["device"]["sent"], json!({"press": 0}));
    assert_eq!(snapshot.get("pending"), Some(&Value::Null));
    session.report(&press(1)).unwrap();
    assert_eq!(
        serde_json::to_value(&session).unwrap()["device"]["sent"],
        json!({})
    );
    assert!(!session.device.pending_edits.has_controls());
}
