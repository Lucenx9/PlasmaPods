use plasmapods::{Device, Model};

fn device(number: &str) -> Device {
    Device {
        model: Model::lookup(number),
        ..Default::default()
    }
}

#[test]
fn cycle_requires_two_supported_modes_even_while_wearing_one_bud() {
    let mut pro = device("A3048");
    assert!(pro.receive(&[4, 0, 4, 0, 6, 0, 0, 1]));
    assert_eq!(
        pro.command("cycle", 14),
        Some([4, 0, 4, 0, 9, 0, 0x1a, 14, 0, 0, 0])
    );
    assert!(pro.receive(&[4, 0, 4, 0, 9, 0, 0x1a, 6, 0, 0, 0]));
    for invalid in [0, 1, 2, 4, 8, 18, 255] {
        assert!(pro.command("cycle", invalid).is_none());
        assert!(!pro.receive(&[4, 0, 4, 0, 9, 0, 0x1a, invalid, 0, 0, 0]));
    }
    assert_eq!(pro.settings["cycle"], 6);
    assert!(pro.receive(&[4, 0, 4, 0, 9, 0, 0x34, 2, 0, 0, 0]));
    assert!(pro.command("cycle", 7).is_none());
    assert!(pro.receive(&[4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0]));
    assert!(pro.command("cycle", 7).is_some());
    pro.mark_sent("allowOff", 0);
    assert!(pro.command("cycle", 7).is_none());
    assert!(device("A3053").command("cycle", 6).is_none());
    for model in ["A2096", "A2084"] {
        assert!(device(model).command("cycle", 7).is_some());
        assert!(device(model).command("cycle", 14).is_none());
    }
}

#[test]
fn press_swipe_and_crown_follow_the_physical_controls() {
    for (model, expected) in [
        ("A1523", [false, false, false]),
        ("A2032", [false, false, false]),
        ("A2565", [true, false, false]),
        ("A3053", [true, false, false]),
        ("A3056", [true, false, false]),
        ("A3531", [true, false, false]),
        ("A3439", [true, true, false]),
        ("A2084", [true, false, false]),
        ("A3048", [true, true, false]),
        ("A3063", [true, true, false]),
        ("A2096", [true, false, true]),
        ("A3454", [true, false, true]),
    ] {
        let mut d = device(model);
        let [press, swipe, crown] = expected;
        let standard = u8::from(model != "A3048");
        for (supported, key, value, code, byte, invalid) in [
            (press, "press", 2, 0x17, 2, 3),
            (swipe, "swipe", 0, 0x25, 2, 2),
            (swipe, "swipeInterval", 1, 0x23, standard, 0),
            (swipe, "swipeInterval", 2, 0x23, standard + 1, 4),
            (swipe, "swipeInterval", 3, 0x23, standard + 2, 255),
            (false, "sleep", 1, 0x35, 1, 2),
            (crown, "crown", 0, 0x1c, 2, 2),
        ] {
            let frame = [4, 0, 4, 0, 9, 0, code, byte, 0, 0, 0];
            assert_eq!(
                d.command(key, value),
                supported.then_some(frame),
                "{model} {key}"
            );
            assert!(d.command(key, invalid).is_none());
            if supported {
                assert!(d.receive(&frame));
                assert_eq!(d.settings[key], value);
            }
        }
    }
}

#[test]
fn multi_byte_controls_wait_for_a_valid_report_before_replacing_a_sent_value() {
    for number in [
        "A2565", "A3053", "A3056", "A3531", "A3441", "A2084", "A3048", "A3063", "A2096", "A3454",
    ] {
        let mut d = device(number);
        assert_eq!(
            d.command("chime", 70),
            Some([4, 0, 4, 0, 9, 0, 0x1f, 70, 0x50, 0, 0])
        );
        assert_eq!(
            d.command("calls", 0),
            Some([4, 0, 4, 0, 9, 0, 0x24, 0, 3, 0, 0])
        );
        assert_eq!(
            d.command("calls", 1),
            Some([4, 0, 4, 0, 9, 0, 0x24, 0, 2, 0, 0])
        );
        for volume in [0, 14, 101] {
            assert!(d.command("chime", volume).is_none());
        }
        assert!(d.command("chime", 15).is_some());
        assert!(d.command("calls", 2).is_none());
        d.mark_sent("calls", 0);
        d.mark_sent("chime", 70);
        for (code, first, second) in [
            (0x24, 0, 0),
            (0x24, 2, 3),
            (0x24, 0, 4),
            (0x24, 0x20, 4),
            (0x24, 0x21, 3),
            (0x1f, 101, 0x50),
            (0x1f, 1, 0xff),
        ] {
            assert!(!d.receive(&[4, 0, 4, 0, 9, 0, code, first, second, 0, 0]));
        }
        assert!(d.settings.is_empty());
        assert_eq!(d.pending_edits.control("calls"), Some(0));
        assert_eq!(d.pending_edits.control("chime"), Some(70));
        assert!(d.receive(&[4, 0, 4, 0, 9, 0, 0x24, 0, 2, 0, 0]));
        assert!(d.receive(&[4, 0, 4, 0, 9, 0, 0x1f, 75, 0x50, 0, 0]));
        assert_eq!(d.settings["calls"], 1);
        assert_eq!(d.settings["chime"], 75);
        assert!(!d.pending_edits.has_controls());
        // AirPods Pro 1 can send 0x20 as the first byte.
        for (action, value) in [(3, 0), (2, 1)] {
            assert!(d.receive(&[4, 0, 4, 0, 9, 0, 0x24, 0x20, action, 0, 0]));
            assert_eq!(d.settings["calls"], value);
        }
    }
    assert!(device("A2032").command("calls", 1).is_none());
    assert!(Device::default().command("chime", 15).is_none());
}

#[test]
fn single_byte_controls_ignore_reserved_tail_bytes() {
    let mut pro = device("A3048");
    assert!(pro.receive(&[4, 0, 4, 0, 9, 0, 13, 3, 0, 1, 2]));
    assert_eq!(pro.settings["mode"], 3);
    assert!(!pro.receive(&[4, 0, 4, 0, 9, 0, 13, 5, 0, 1, 2]));
}

#[test]
fn charge_limit_requires_a_pro_three_and_a_confirmed_setting() {
    let report = |value| [4, 0, 4, 0, 9, 0, 0x3b, value, 0, 0, 0];
    let mut pro = device("A3063");
    assert!(pro.command("optimized", 1).is_none());
    assert!(!pro.receive(&report(3)));
    assert!(pro.command("optimized", 1).is_none());
    assert!(pro.receive(&report(1)));
    assert_eq!(pro.command("optimized", 0), Some(report(2)));
    pro.mark_sent("optimized", 0);
    assert!(!pro.receive(&report(0)));
    assert_eq!(pro.settings["optimized"], 1);
    assert_eq!(pro.pending_edits.control("optimized"), Some(0));
    assert!(pro.receive(&report(2)));
    assert_eq!(pro.settings["optimized"], 0);
    assert_eq!(pro.command("optimized", 1), Some(report(1)));
    assert!(!pro.pending_edits.has_controls());
    assert!(pro.command("optimized", 2).is_none());
    for model in ["A3048", "A2096", "A3053", "A9999"] {
        let mut other = device(model);
        other.receive(&report(1));
        assert!(other.command("optimized", 0).is_none());
    }
}
