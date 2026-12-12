use plasmapods::*;

#[test]
fn partial_battery_reports_preserve_other_components_until_explicitly_unavailable() {
    let mut device = Device::default();
    let frame = [
        4, 0, 4, 0, 4, 0, 3, 2, 1, 92, 2, 0, 4, 1, 86, 2, 0, 8, 1, 64, 1, 0,
    ];
    assert!(device.receive(&frame));
    assert_eq!(device.levels, [Some(86), Some(92), Some(64)]);
    assert_eq!(device.charging, [false, false, true]);
    assert!(device.receive(&[4, 0, 4, 0, 4, 0, 2, 2, 1, 92, 2, 0, 4, 1, 86, 2, 0]));
    assert_eq!(device.levels[2], Some(64));
    assert!(device.charging[2]);
    assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 8, 1, 255, 4, 0]));
    assert_eq!(device.levels[0], Some(86));
    assert!(!device.charging[2]);
    assert_eq!(device.levels[2], None);
}

#[test]
fn truncated_notifications_never_replace_live_state() {
    let mut d = Device::default();
    let frame = [4, 0, 4, 0, 4, 0, 1, 4, 1, 0, 2, 0];
    assert!(d.receive(&frame));
    for n in 0..frame.len() {
        assert!(!d.receive(&frame[..n]));
    }
    assert_eq!(d.levels[0], Some(0));
    assert!(d.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, 255, 4, 0]));
    assert_eq!(d.levels[0], None);
}

#[test]
fn commands_are_checked_and_modes_come_back_from_the_device() {
    let mut d = Device {
        model: Model::lookup("A3048"),
        ..Device::default()
    };
    assert_eq!(
        d.command("mode", 4),
        Some([4, 0, 4, 0, 9, 0, 13, 4, 0, 0, 0])
    );
    assert!(d.settings.is_empty());
    assert!(d.receive(&[4, 0, 4, 0, 9, 0, 13, 3, 0, 0, 0]));
    assert_eq!(d.settings["mode"], 3);
    assert_eq!(d.command("conversation", 0).unwrap()[7], 2);
    for (key, n) in [
        ("mode", 5),
        ("mode", 0),
        ("conversation", 2),
        ("level", 101),
        ("raw", 1),
    ] {
        assert!(d.command(key, n).is_none());
    }
}

#[test]
fn first_ear_report_is_a_baseline_and_limits_follow_actual_usage() {
    let mut d = Device {
        model: Model::lookup("A3048"),
        ..Device::default()
    };
    assert_eq!(d.worn, None);
    assert!(!d.receive(&[4, 0, 4, 0, 6, 0, 0]));
    assert!(d.receive(&[4, 0, 4, 0, 6, 0, 0, 1]));
    assert_eq!(d.worn, Some(1));
    assert!(d.command("mode", 2).is_none());
    assert!(d.receive(&[4, 0, 4, 0, 9, 0, 27, 1, 0, 0, 0]));
    assert!(d.command("mode", 2).is_some());
    assert!(d.receive(&[4, 0, 4, 0, 6, 0, 0, 0]));
    assert_eq!(d.worn, Some(2));
}

#[test]
fn sent_settings_never_override_a_report_from_the_device() {
    let mut device = Device::default();
    device.mark_sent("conversation", 1);
    assert!(!device.settings.contains_key("conversation"));
    assert_eq!(device.sent["conversation"], 1);
    assert!(device.receive(&[4, 0, 4, 0, 9, 0, 40, 2, 0, 0, 0]));
    assert_eq!(device.settings["conversation"], 0);
    assert!(device.sent.is_empty());
}
