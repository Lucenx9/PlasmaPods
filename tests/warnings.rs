use plasmapods::{Session, Warning};

const ANC: &[u8] = &[4, 0, 4, 0, 9, 0, 13, 2, 0, 0, 0];
const TRANSPARENT: &[u8] = &[4, 0, 4, 0, 9, 0, 13, 3, 0, 0, 0];

#[test]
fn mode_feedback_preserves_an_unsaved_choice_until_retry() {
    let mut session = Session::new("ready", false);
    session.report_control_save("level", 0, Err(anyhow::anyhow!("Could not save settings")));
    session.sent("mode", 2);
    session.expire_edits(session.edit_deadline().unwrap());
    assert_eq!(session.error, "Could not save settings");
    session.sent("mode", 2);
    session.report(TRANSPARENT);
    assert_eq!(session.error, "Could not save settings");
    session.report_control_save("level", 0, Ok(()));
    // The mode the AirPods chose is still news once the save succeeds.
    assert!(session.error.contains("different"));
    session.report(ANC);
    assert!(session.error.is_empty());
}

#[test]
fn a_resolved_warning_uncovers_the_one_it_hid() {
    let mut session = Session::new("ready", false);
    // The newest warning wins, whatever the order of the causes.
    for (rule, error) in [
        (false, "Could not send command"),
        (true, "Could not apply listening profile"),
        (true, "Could not apply listening profile"),
        (false, "Could not send command"),
    ] {
        session.show_warnings([(Warning::Profile, rule), (Warning::Controls, true)]);
        assert_eq!(session.error, error);
    }
}

#[test]
fn a_mode_change_keeps_warnings_about_other_settings() {
    let mut session = Session::new("ready", false);
    session.show_warnings([(Warning::Controls, true)]);
    session.sent("mode", 2);
    assert_eq!(session.error, "Could not send command");
    session.report(TRANSPARENT);
    session.sent("mode", 2);
    session.report(ANC);
    assert_eq!(session.error, "Could not send command");
}
