use plasmapods::*;

fn pro_two() -> Device {
    Device {
        model: Some(Model::lookup("A3048").unwrap()),
        ..Device::default()
    }
}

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
    let mut d = pro_two();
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
    let mut d = pro_two();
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
    assert_eq!(device.pending_edits.control("conversation"), Some(1));
}

#[test]
fn confirmation_replaces_an_unconfirmed_setting() {
    let mut device = Device::default();
    device.mark_sent("conversation", 1);
    assert!(device.receive(&[4, 0, 4, 0, 9, 0, 40, 2, 0, 0, 0]));
    assert_eq!(device.settings["conversation"], 0);
    assert!(!device.pending_edits.has_controls());
}

#[test]
fn stem_controls_require_a_compatible_profile_and_explicit_opt_in() {
    let mut device = pro_two();
    let press = [4, 0, 4, 0, 0x19, 0, 6, 1];
    assert_eq!(device.press(&press), None);
    let frame = device.command("stem", 1).unwrap();
    assert_eq!(frame, [4, 0, 4, 0, 9, 0, 0x39, 6, 0, 0, 0]);
    device.mark_sent("stem", 1);
    assert_eq!(device.press(&press), Some(Press::Double));
    assert_eq!(
        device.press(&[4, 0, 4, 0, 0x19, 0, 7, 2]),
        Some(Press::Triple)
    );
    assert_eq!(device.press(&[4, 0, 4, 0, 0x19, 0, 7, 0]), None);
}

// Synthetic reports. EarPort d77e0d3 uses bits 1, 2 and 4 for one, two and three presses.
#[test]
fn a_recording_requests_the_press_that_mutes() {
    let mut device = pro_two();
    let mut masks = Vec::new();
    let mut request = |device: &mut Device, recording: bool| {
        let press = recording.then(|| device.mute_press(None));
        let frame = device.report_mute_press(press);
        masks.push(frame.map(|frame| (frame[6], frame[7])));
    };
    for recording in [false, true, true, false] {
        request(&mut device, recording);
    }
    // Changing tracks with the stem keeps working, and its write replaces the mask.
    for tracks in [1, 0] {
        device.mark_sent("stem", tracks);
        request(&mut device, true);
    }
    // A double press mutes if a single press ends the call.
    device.receive(&[4, 0, 4, 0, 9, 0, 0x24, 0, 2, 0, 0]);
    request(&mut device, true);
    // A choice counts before the AirPods confirm it.
    device.mark_sent("calls", 0);
    request(&mut device, true);
    let expected = [
        None,
        Some(1),
        None,
        Some(0),
        Some(7),
        Some(1),
        Some(2),
        Some(1),
    ];
    assert_eq!(masks, expected.map(|mask| mask.map(|mask| (0x39, mask))));
}

#[test]
fn only_supported_stems_report_presses() {
    for (model, kind, bud, expected) in [
        ("A3048", 5, 1, Some(Press::Single)),
        ("A3048", 6, 2, Some(Press::Double)),
        ("A3048", 7, 1, Some(Press::Triple)),
        ("A3048", 8, 1, None),
        ("A3048", 5, 0, None),
        ("A3053", 5, 1, None),
        ("A3454", 5, 1, None),
    ] {
        let device = Device {
            model: Model::lookup(model),
            ..Default::default()
        };
        let press = device.reported_press(&[4, 0, 4, 0, 0x19, 0, kind, bud]);
        assert_eq!(press, expected, "{model} {kind} {bud}");
    }
}

#[test]
fn headphones_never_accept_stem_controls() {
    let device = Device {
        model: Model::lookup("A3454"),
        stem: true,
        ..Default::default()
    };
    let press = [4, 0, 4, 0, 0x19, 0, 6, 1];
    assert_eq!(device.press(&press), None);
    assert!(device.command("stem", 1).is_none());
}

const VOLUME: audio::ConversationPolicy = audio::ConversationPolicy {
    mode: 0,
    volume: 25,
    resume: false,
};

fn conversation_packet(status: u8) -> [u8; 10] {
    [4, 0, 4, 0, 0x4b, 0, 1, 1, 0, status]
}

#[test]
fn disabled_conversation_ignores_late_speech() {
    let mut device = pro_two();
    let on = [4, 0, 4, 0, 9, 0, 0x28, 1, 0, 0, 0];
    let off = [4, 0, 4, 0, 9, 0, 0x28, 2, 0, 0, 0];
    let pause = audio::ConversationPolicy {
        mode: 2,
        volume: 0,
        resume: true,
    };
    assert!(device.receive(&on));
    assert!(!device.receive(&[4, 0, 4, 0, 9, 0, 0x28, 2, 1, 0, 0]));
    assert!(!device.conversation_disabled());
    device.mark_sent("conversation", 0);
    for confirmed in [false, true] {
        if confirmed {
            assert!(device.receive(&off));
        }
        for status in [1, 2, 3, 6] {
            let frame = conversation_packet(status);
            assert!(VOLUME.speech(&device, &frame).is_none());
            assert!(pause.speech(&device, &frame).is_none());
        }
    }
    assert!(device.receive(&on));
    let speech = VOLUME.speech(&device, &conversation_packet(1)).unwrap();
    assert_eq!(speech.limit, 25);
}

#[test]
fn rapid_conversation_reversal_keeps_off_through_the_first_on_report() {
    let on = [4, 0, 4, 0, 9, 0, 0x28, 1, 0, 0, 0];
    let off = [4, 0, 4, 0, 9, 0, 0x28, 2, 0, 0, 0];
    for final_report in [on, off] {
        let mut session = Session::new("ready", false);
        session.device.model = Model::lookup("A3048");
        session.sent("conversation", 1);
        session.sent("conversation", 0);
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x25, 1, 0, 0, 0])
            .unwrap();
        session.report(&on).unwrap();
        assert_eq!(session.device.settings["conversation"], 1);
        assert_eq!(
            serde_json::to_value(&session).unwrap()["device"]["pendingEdits"],
            serde_json::json!({"conversation": {"value": 0, "state": "sent"}})
        );
        assert!(
            VOLUME
                .speech(&session.device, &conversation_packet(1))
                .is_none()
        );
        session.report(&final_report).unwrap();
        assert_eq!(
            serde_json::to_value(&session).unwrap()["device"]["pendingEdits"],
            serde_json::json!({})
        );
        assert_eq!(session.device.conversation_disabled(), final_report == off);
    }
}

#[test]
fn conversation_events_are_bounded_and_only_for_adaptive_models() {
    let mut d = pro_two();
    let disabled = audio::ConversationPolicy::default();
    for (status, limit) in [
        (1, 25),
        (2, 15),
        (3, 25),
        (4, 100),
        (6, 100),
        (7, 100),
        (8, 100),
        (9, 100),
    ] {
        let frame = conversation_packet(status);
        assert_eq!(VOLUME.speech(&d, &frame).unwrap().limit, limit);
        assert!(disabled.speech(&d, &frame).is_none());
    }
    assert!(VOLUME.speech(&d, &conversation_packet(5)).is_none());
    assert!(VOLUME.speech(&d, &conversation_packet(1)[..9]).is_none());
    d.model = Model::lookup("A2096");
    assert!(VOLUME.speech(&d, &conversation_packet(1)).is_none());
}

#[test]
fn before_identification_speech_can_continue_volume_or_end_a_pause() {
    let device = Device::default();
    let pause = audio::ConversationPolicy {
        mode: 2,
        volume: 25,
        resume: true,
    };
    for (status, resume) in [
        (1, None),
        (2, None),
        (3, None),
        (4, Some(true)),
        (6, Some(true)),
        (7, Some(true)),
        (8, Some(false)),
        (9, Some(false)),
    ] {
        let frame = conversation_packet(status);
        assert_eq!(
            pause.speech(&device, &frame).map(|s| s.resume),
            resume,
            "status {status}"
        );
        let volume = audio::ConversationPolicy { mode: 1, ..pause };
        let continued = match status {
            2 => Some((15, false)),
            1 | 3 => Some((25, false)),
            _ => None,
        };
        assert_eq!(
            volume.speech(&device, &frame).map(|s| (s.limit, s.start)),
            continued,
            "status {status}"
        );
    }
}

#[test]
fn statuses_8_and_9_block_resume_even_when_enabled() {
    let device = pro_two();
    for (status, resume, expected) in [
        (6, true, true),
        (4, false, false),
        (6, false, false),
        (7, false, false),
        (8, true, false),
        (9, true, false),
    ] {
        let frame = conversation_packet(status);
        let policy = audio::ConversationPolicy {
            mode: 2,
            volume: 0,
            resume,
        };
        let speech = policy.speech(&device, &frame).unwrap();
        assert_eq!(
            (speech.limit, speech.start, speech.resume),
            (100, false, expected)
        );
    }
}

#[test]
fn ear_reports_keep_primary_and_secondary_positions_without_guessing_sides() {
    let mut device = Device::default();
    device.receive(&[4, 0, 4, 0, 6, 0, 0, 2]);
    assert_eq!(
        (device.positions, device.worn),
        (Some([Position::InEar, Position::InCase]), Some(1))
    );
    device.receive(&[4, 0, 4, 0, 6, 0, 2, 4]);
    assert_eq!(device.positions, Some([Position::InEar, Position::InCase]));
}

#[test]
fn optimized_charge_holds_the_level_without_a_low_charge_warning() {
    let mut session = Session::new("sync", false);
    let mut alerts = Alerts::default();
    let status = |component, value, state| [4, 0, 4, 0, 4, 0, 1, component, 1, value, state, 0];
    session.report(&status(4, 19, 5)).unwrap();
    assert_eq!(session.device.levels[0], Some(19));
    assert_eq!(alerts.update(&session.device), None);
    session.report(&status(8, 80, 5)).unwrap();
    let state = serde_json::to_value(&session.device).unwrap();
    assert_eq!(state["optimized"], serde_json::json!([true, false, true]));
    session.report(&status(4, 19, 2)).unwrap();
    assert_eq!(alerts.update(&session.device), Some(19));
    session.report(&status(8, 101, 5)).unwrap();
    assert_eq!(session.device.levels[2], None);
    let state = serde_json::to_value(&session.device).unwrap();
    assert_eq!(state["optimized"], serde_json::json!([false, false, false]));
}

#[test]
fn secondary_versions_are_public_but_serials_and_updater_are_private() {
    let mut device = Device::default();
    let mut frame = vec![4, 0, 4, 0, 0x1d, 0, 2, 0xd5, 0, 4, 0];
    frame.extend(b"Pods\0A3063\0Apple\0SECRET\0FW1\0FW2\0v1.0\0UPDATER\0LEFT\0RIGHT\0");
    let end = frame.len();
    frame.extend(b"9441861\0");
    assert!(device.receive(&frame));
    let state = serde_json::to_value(&device).unwrap();
    assert_eq!(state["firmware"], "FW1");
    assert_eq!(
        state["extra_firmware"],
        serde_json::json!(["FW2", "v1.0", "9441861"])
    );
    for private in ["SECRET", "LEFT", "RIGHT", "UPDATER"] {
        assert!(!state.to_string().contains(private));
        assert!(!format!("{device:?}").contains(private));
    }
    assert!(device.receive(&frame[..end]));
    assert_eq!(
        serde_json::to_value(&device).unwrap()["extra_firmware"],
        serde_json::json!(["FW2", "v1.0", null])
    );
}

#[test]
fn runtime_requires_recent_discharge_on_the_same_component() {
    let mut device = Device::default();
    let mut discharge = Discharge::default();
    for (time, left, right) in [(0, 85, 95), (300, 82, 94), (900, 80, 90)] {
        assert!(device.receive(&[4, 0, 4, 0, 4, 0, 2, 4, 1, left, 2, 0, 2, 1, right, 2, 0]));
        discharge.record(&device, std::time::Duration::from_secs(time));
        if time < 900 {
            assert!(
                discharge
                    .estimate(0, std::time::Duration::from_secs(time))
                    .is_none()
            );
        }
    }
    assert_eq!(
        discharge.estimate(0, std::time::Duration::from_secs(900)),
        Some((20, 240))
    );
    assert_eq!(
        discharge.estimate(1, std::time::Duration::from_secs(900)),
        Some((20, 270))
    );
    assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, 80, 5, 0]));
    let seconds = std::time::Duration::from_secs;
    assert_eq!(discharge.next_expiry(seconds(900)), Some(seconds(1801)));
    assert_eq!(discharge.next_expiry(seconds(1801)), None);
    discharge.record(&device, std::time::Duration::from_secs(1200));
    assert!(
        discharge
            .estimate(0, std::time::Duration::from_secs(1200))
            .is_none()
    );
    assert!(
        discharge
            .estimate(1, std::time::Duration::from_secs(1200))
            .is_some()
    );
    assert!(
        discharge
            .estimate(1, std::time::Duration::from_secs(1801))
            .is_none()
    );
}

#[test]
fn malformed_reports_leave_the_entire_device_unchanged() {
    fn paired() -> Device {
        let mut device = pro_two();
        assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, 86, 2, 0]));
        assert!(device.receive(&[4, 0, 4, 0, 6, 0, 0, 0]));
        device.mark_sent("level", 42);
        device
    }

    let original = paired();
    let mut session = Session::new("ready", false);
    session.device = paired();
    let deadline = session.edit_deadline().unwrap();
    let mut reject = |frame: &[u8]| {
        assert!(!session.device.receive(frame), "accepted {frame:?}");
        assert_eq!(session.device, original, "partial update from {frame:?}");
        assert_eq!(session.edit_deadline(), Some(deadline), "frame {frame:?}");
    };

    let battery = [4, 0, 4, 0, 4, 0, 2, 4, 1, 10, 1, 0, 8, 1, 64, 2, 0];
    let position = [4, 0, 4, 0, 6, 0, 1, 2];
    let level = [4, 0, 4, 0, 9, 0, 0x2e, 55, 0, 0, 0];

    for frame in [&battery[..], &position, &level] {
        assert!(paired().receive(frame));
        for end in 0..frame.len() {
            reject(&frame[..end]);
        }
    }

    // A second, conflicting level for the same bud cannot be a fresh reading.
    reject(&[4, 0, 4, 0, 4, 0, 2, 4, 1, 86, 2, 0, 4, 1, 5, 2, 0]);

    // Exhaust the byte domain without relying on a random seed.
    for value in (0..=u8::MAX).filter(|v| *v != 2) {
        let mut wrong_count = battery;
        wrong_count[6] = value;
        reject(&wrong_count);
    }
    for value in (0..=u8::MAX).filter(|v| !matches!(v, 2 | 4 | 8)) {
        let mut unknown_case = battery;
        unknown_case[12] = value;
        reject(&unknown_case);
    }
    for value in 4..=u8::MAX {
        let mut invalid_position = position;
        invalid_position[7] = value;
        reject(&invalid_position);
    }
    for value in 101..=u8::MAX {
        let mut invalid_level = level;
        invalid_level[7] = value;
        reject(&invalid_level);
    }
}

#[test]
fn discharge_tracks_fresh_readings_between_samples() {
    let mut device = Device::default();
    let mut discharge = Discharge::default();
    let seconds = std::time::Duration::from_secs;
    for (time, level) in [(0, 85), (300, 82), (900, 80), (930, 79)] {
        assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, level, 2, 0]));
        discharge.record(&device, seconds(time));
    }
    assert_eq!(discharge.next_expiry(seconds(930)), Some(seconds(1831)));
    assert_eq!(discharge.estimate(0, seconds(930)), Some((23, 204)));
    // A rise from 79 back to the last minute sample still ends the discharge.
    assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, 80, 2, 0]));
    discharge.record(&device, seconds(960));
    assert_eq!(discharge.estimate(0, seconds(960)), None);
}

#[test]
fn discharge_uses_the_oldest_reading_still_in_the_last_hour() {
    let mut device = Device::default();
    let mut discharge = Discharge::default();
    let seconds = std::time::Duration::from_secs;
    // At 3601s only the second 90% Reading is still in the window.
    for (time, level) in [
        (0, 90),
        (1, 90),
        (901, 87),
        (1801, 87),
        (2701, 87),
        (3601, 87),
    ] {
        assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, level, 2, 0]));
        discharge.record(&device, seconds(time));
    }
    assert_eq!(discharge.estimate(0, seconds(3601)), Some((3, 1740)));
    assert_eq!(discharge.next_expiry(seconds(3601)), Some(seconds(4502)));
    discharge.record(&device, seconds(3602));
    assert_eq!(discharge.estimate(0, seconds(3602)), None);
}

#[test]
fn three_battery_readings_over_fifteen_minutes_give_an_estimate() {
    let seconds = std::time::Duration::from_secs;
    let end = 15 * 60;
    // Both buds lose five points. Only the left reports between the endpoints.
    let both = |level| [4, 0, 4, 0, 4, 0, 2, 4, 1, level, 2, 0, 2, 1, level, 2, 0];
    let left = [4, 0, 4, 0, 4, 0, 1, 4, 1, 82, 2, 0];
    for middle in 1..end {
        let mut device = Device::default();
        let mut discharge = Discharge::default();
        for (time, frame) in [(0, &both(85)[..]), (middle, &left), (end, &both(80))] {
            assert!(device.receive(frame));
            discharge.record(&device, seconds(time));
        }
        let estimates = [0, 1].map(|slot| discharge.estimate(slot, seconds(end)));
        assert_eq!(estimates, [Some((20, 240)), None], "middle at {middle}s");
        // A duplicate at the same instant cannot supply the missing Reading.
        discharge.record(&device, seconds(end));
        assert_eq!(discharge.estimate(1, seconds(end)), None);
    }
}

#[test]
fn fresh_readings_still_need_fifteen_minutes_and_a_three_point_drop() {
    let seconds = std::time::Duration::from_secs;
    // The third Reading falls one second or one percentage point short.
    for third in [(899, 82), (900, 83)] {
        let mut device = Device::default();
        let mut discharge = Discharge::default();
        for (time, level) in [(0, 85), (30, 84), third, (901, 82)] {
            assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, level, 2, 0]));
            discharge.record(&device, seconds(time));
            assert_eq!(discharge.estimate(0, seconds(time)).is_some(), time == 901);
        }
    }
}
