use plasmapods::{Device, Model, Session};

fn info(number: &str) -> Vec<u8> {
    let mut packet = vec![4, 0, 4, 0, 0x1d, 0, 2, 0xd5, 0, 4, 0];
    packet.extend(format!("A3048\0{number}\0Apple Inc.\0PRIVATE-SERIAL\0TEST-FW\0").bytes());
    packet
}

#[test]
fn identify_by_number_not_name_without_exposing_serials() {
    let mut d = Device::default();
    assert!(d.receive(&info("A3053")));
    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(json["model"]["name"], "AirPods 4");
    assert!(!json.to_string().contains("PRIVATE-SERIAL"));
}

#[test]
fn pro_2_lightning_keeps_the_reported_hardware_number_and_all_capabilities() {
    let pro2 = Model::lookup("A2698").expect("known Lightning model");
    for number in ["A2618", "A2619"] {
        let mut device = Device::default();
        assert!(device.receive(&info(number)), "{number}");
        assert_eq!(device.model, Some(Model { number, ..pro2 }), "{number}");
    }
}

#[test]
fn swipe_interval_can_precede_identification() {
    for (number, expected) in [("A3047", 2), ("A3063", 1), ("A3439", 1)] {
        let mut d = Device::default();
        d.receive(&[4, 0, 4, 0, 9, 0, 0x23, 1, 0, 0, 0]);
        d.receive(&[4, 0, 4, 0, 9, 0, 0x23, 2, 1, 0, 0]);
        assert!(!d.settings.contains_key("swipeInterval"));
        d.receive(&info(number));
        assert_eq!(d.settings["swipeInterval"], expected, "{number}");
        d.receive(&[4, 0, 4, 0, 9, 0, 0x23, 0, 0, 0, 0]);
        d.receive(&info(number));
        assert_eq!(d.settings["swipeInterval"], 1, "{number}");
    }
}

#[test]
fn early_swipe_interval_keeps_the_last_valid_byte_for_the_identified_model() {
    for (number, expected) in [("A3047", 2), ("A3063", 3), ("A3439", 3)] {
        let mut d = Device::default();
        for byte in [1, 3] {
            d.receive(&[4, 0, 4, 0, 9, 0, 0x23, byte, 0, 0, 0]);
        }
        d.receive(&info(number));
        assert_eq!(d.settings.get("swipeInterval"), Some(&expected), "{number}");
    }
}

#[test]
fn headset_battery_can_precede_model_and_is_not_a_left_bud() {
    let mut d = Device::default();
    let battery = [4, 0, 4, 0, 4, 0, 1, 1, 1, 81, 1, 0];
    assert!(d.receive(&battery));
    assert!(d.headphones);
    assert!(d.receive(&info("A2096")));
    assert_eq!(d.levels, [Some(81), None, None]);
    assert!(d.charging[0]);
    assert!(!d.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, 3, 2, 0]));
    assert_eq!(d.levels[0], Some(81));
    assert!(d.receive(&[4, 0, 4, 0, 6, 0, 0, 1]));
    assert!(d.command("mode", 2).is_some());
    assert!(d.command("mode", 4).is_none());
    assert!(d.command("one", 1).is_none());
    assert!(d.receive(&[4, 0, 4, 0, 4, 0, 1, 1, 1, 255, 4, 0]));
    assert_eq!(d.levels, [None; 3]);
    assert!(!d.charging[0]);
}

#[test]
fn profiles_enforce_listening_modes_and_accessories() {
    for (numbers, modes, buds) in [
        (
            "A1523 A1722 A2032 A2031 A2565 A2564 A3053 A3050 A3054",
            0,
            true,
        ),
        ("A2084 A2083", 3, true),
        (
            "A3056 A3055 A3057 A3531 A3532 A3533 A3439 A3440 A3441",
            4,
            true,
        ),
        (
            "A2931 A2699 A2698 A2618 A2619 A3047 A3048 A3049 A3063 A3064 A3065",
            4,
            true,
        ),
        ("A2096 A3184", 3, false),
        ("A3454", 4, false),
    ] {
        for number in numbers.split_whitespace() {
            let mut d = Device::default();
            assert!(d.receive(&info(number)), "{number}");
            if d.supports("allowOff") {
                assert!(d.receive(&[4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0]));
            }
            assert_eq!(d.available_modes().len(), modes, "{number}");
            assert_eq!(d.command("mode", 4).is_some(), modes == 4);
            assert_eq!(d.command("conversation", 1).is_some(), modes == 4);
            assert_eq!(d.command("microphone", 0).is_some(), buds);
            assert_eq!(d.command("one", 1).is_some(), buds && modes > 0);
        }
    }
}

#[test]
fn unknown_metadata_completes_sync_without_unlocking_device_commands() {
    let mut session = Session::new("sync", false);
    session.report(&info("A9999"));
    assert_eq!(session.status, "ready");
    assert!(session.device.model.is_none());
    assert!(session.device.command("mode", 1).is_none());
}

#[test]
fn truncated_info_cannot_unlock_controls() {
    let mut d = Device::default();
    let packet = info("A3048");
    for n in 0..packet.len() - "PRIVATE-SERIAL\0TEST-FW\0".len() {
        assert!(!d.receive(&packet[..n]));
    }
    assert!(!d.receive(&info("")));
    assert!(!d.supports("mode"));
}

#[test]
fn conflicting_reports_cannot_change_identity() {
    let mut d = Device::default();
    assert!(d.receive(&info("A3048")));
    assert!(!d.receive(&info("A2096")));
    assert!(!d.receive(&[4, 0, 4, 0, 4, 0, 1, 1, 1, 50, 2, 0]));
    assert!(d.supports("conversation"));
}

#[test]
fn invalid_mixed_report_cannot_replace_the_headset_gauge() {
    let mut device = Device::default();
    assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 1, 1, 81, 2, 0]));
    assert!(!device.receive(&[4, 0, 4, 0, 4, 0, 2, 4, 1, 74, 2, 0, 1, 1, 50, 1, 0]));
    assert_eq!(
        (device.headphones, device.levels),
        (true, [Some(81), None, None])
    );
}

#[test]
fn off_requires_an_extra_switch_only_on_pro_two_and_three() {
    for number in [
        "A3056", "A3531", "A3441", "A3454", "A2096", "A2084", "A3048", "A2699", "A3063",
    ] {
        let mut d = Device::default();
        assert!(d.receive(&info(number)));
        let extra_switch = matches!(number, "A3048" | "A2699" | "A3063");
        assert_eq!(d.command("allowOff", 1).is_some(), extra_switch, "{number}");
        d.receive(&[4, 0, 4, 0, 9, 0, 0x34, 2, 0, 0, 0]);
        assert_eq!(d.command("mode", 1).is_some(), !extra_switch, "{number}");
    }
}

#[test]
fn alias_bytes_are_independent_of_identity_and_private_details() {
    let mut d = Device::default();
    let mut packet = info("A3048");
    packet[11] = 0xff;
    packet.extend(b"FW2\0HW\0UPDATER\0LEFT123\0RIGHT456\0");
    assert!(d.receive(&packet));
    assert!(d.supports("mode"));
    let json = serde_json::to_string(&d).unwrap();
    assert!(json.contains("TEST-FW"));
    for secret in ["PRIVATE-SERIAL", "LEFT123", "RIGHT456"] {
        assert!(!json.contains(secret));
        assert!(!format!("{d:?}").contains(secret));
    }
}

#[test]
fn rename_counts_utf8_bytes_and_requires_a_profile() {
    let mut device = Device::default();
    assert!(device.rename("Pods").is_none());
    device.receive(&info("A3048"));
    assert_eq!(
        device.rename(" È ").unwrap(),
        [4, 0, 4, 0, 0x1a, 0, 1, 2, 0, 0xc3, 0x88]
    );
    for invalid in [" ", "a\0b", "a\nb", &"È".repeat(128)] {
        assert!(device.rename(invalid).is_none());
    }
}

#[test]
fn the_primary_bud_can_change_within_a_family() {
    let mut device = Device::default();
    for number in ["A2698", "A2699"] {
        assert!(device.receive(&info(number)));
    }
    assert_eq!(device.model.unwrap().number, "A2699");
    assert!(device.supports("mode"));
    assert!(!device.receive(&info("A3056")));
}

#[test]
fn profiles_select_their_physical_design() {
    for (numbers, design) in [
        ("A1523 A2032", "classic"),
        ("A2565", "third"),
        ("A3053 A3056 A3531", "open"),
        ("A2084 A3048", "pro"),
        ("A3063", "pro3"),
        ("A2096 A3454", "max"),
    ] {
        for number in numbers.split_whitespace() {
            let model = Model::lookup(number).unwrap();
            assert_eq!(
                serde_json::to_value(model).unwrap()["design"],
                design,
                "{number}"
            );
        }
    }
}

const OFF_ALLOWED: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0];
const OFF_BLOCKED: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x34, 2, 0, 0, 0];

#[track_caller]
fn assert_off_available(device: &Device, enabled: bool) {
    assert_eq!(device.available_modes().contains(&1), enabled);
    assert_eq!(device.command("mode", 1).is_some(), enabled);
    assert_eq!(device.command("cycle", 7).is_some(), enabled);
}

#[test]
fn off_requires_confirmation_for_direct_and_stem_selection() {
    for number in ["A3048", "A3063"] {
        let mut d = Device::default();
        assert!(d.receive(&info(number)));
        assert_off_available(&d, false);
        assert_eq!(d.command("allowOff", 1), Some(OFF_ALLOWED));
        d.mark_sent("allowOff", 1);
        assert_off_available(&d, false);
        assert!(d.receive(&OFF_ALLOWED));
        assert_off_available(&d, true);
        assert_eq!(d.command("allowOff", 0), Some(OFF_BLOCKED));
        d.mark_sent("allowOff", 0);
        assert_off_available(&d, false);
        assert!(d.receive(&OFF_BLOCKED));
        assert_off_available(&d, false);
    }
}

#[test]
fn an_earlier_enable_report_cannot_unlock_off_after_disabling_it() {
    for (number, readback) in [("A3048", OFF_BLOCKED), ("A3063", OFF_ALLOWED)] {
        let mut session = Session::new("ready", false);
        session.report(&info(number)).unwrap();
        session.sent("allowOff", 1);
        session.sent("allowOff", 0);
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
            .unwrap();
        assert!(
            session
                .report(&[4, 0, 4, 0, 9, 0, 0x34, 0, 0, 0, 0])
                .is_none()
        );
        session.report(&OFF_ALLOWED).unwrap();
        assert_off_available(&session.device, false);
        assert_eq!(session.device.settings["allowOff"], 1);
        assert_eq!(
            serde_json::to_value(&session).unwrap()["device"]["pendingEdits"],
            serde_json::json!({"allowOff": {"value": 0, "state": "sent"}})
        );

        session.report(&readback).unwrap();
        assert_eq!(
            serde_json::to_value(&session).unwrap()["device"]["pendingEdits"],
            serde_json::json!({})
        );
        assert_off_available(&session.device, readback == OFF_ALLOWED);
    }
}

#[test]
fn off_permission_waits_for_the_latest_change_in_a_burst() {
    let confirmed = serde_json::json!({});
    let pending = serde_json::json!({"allowOff": {"value": 0, "state": "sent"}});
    for (first, second, reports, expected, final_report) in [
        // The first Reading matches the latest choice. Access to Off stays gated.
        (1, 0, [OFF_ALLOWED, OFF_BLOCKED], &confirmed, OFF_ALLOWED),
        (1, 0, [OFF_ALLOWED, OFF_BLOCKED], &confirmed, OFF_BLOCKED),
        (0, 1, [OFF_BLOCKED, OFF_ALLOWED], &confirmed, OFF_BLOCKED),
        // The first disable could have been rejected. Both earlier writes can read On.
        (0, 1, [OFF_ALLOWED, OFF_ALLOWED], &pending, OFF_BLOCKED),
    ] {
        let mut session = Session::new("ready", false);
        session.report(&info("A3063")).unwrap();
        for value in [first, second, first] {
            session.sent("allowOff", value);
        }
        for report in reports {
            session.report(&report).unwrap();
            assert_eq!(
                &serde_json::to_value(&session).unwrap()["device"]["pendingEdits"],
                expected
            );
            assert_off_available(&session.device, false);
        }
        session.report(&final_report).unwrap();
        assert_eq!(
            serde_json::to_value(&session).unwrap()["device"]["pendingEdits"],
            serde_json::json!({})
        );
        assert_off_available(&session.device, final_report == OFF_ALLOWED);
    }
}
