use plasmapods::audio::{Player, Sink};
use serde_json::json;

#[test]
fn match_the_exact_airpods_sink_not_the_first_or_default() {
    let list = [
        json!({"name":"alsa_output.builtin"}),
        json!({"name":"bluez_output.00_11_22_33_44_55_66.1"}),
        json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","properties":{"api.bluez5.codec":"aac"},
            "volume":{"front-left":{"value":32768}},"mute":true}),
    ];
    let out = Sink::select(&list, "00:11:22:33:44:55").unwrap();
    assert_eq!((out.volume, out.muted), (50, true));
    assert_eq!(out.codec, "AAC");
    assert!(Sink::select(&list, "00:11:22:33:44:56").is_none());
}

#[test]
fn pause_only_players_routed_exclusively_to_the_airpods() {
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let out = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let stream = |sink, pid, corked| json!({"sink":sink, "corked":corked, "properties":{"application.process.id":pid}});
    let native = |pid| Player {
        pid,
        desktop: String::new(),
    };
    let music = stream(42, "345", false);
    assert!(out.routes_player(std::slice::from_ref(&music), &native(345), true));
    assert!(!out.routes_player(std::slice::from_ref(&music), &native(346), true));
    assert!(!out.routes_player(&[stream(42, "345", true)], &native(345), true));
    assert!(!out.routes_player(&[stream(18, "345", false)], &native(345), true));
    assert!(!out.routes_player(&[music, stream(18, "345", false)], &native(345), true));
}

#[test]
fn identify_sandboxed_players_without_pausing_ambiguous_routes() {
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let out = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let spotify = Player {
        pid: 432,
        desktop: "com.spotify.Client".into(),
    };
    let flatpak = json!({"sink":42,"corked":false,"properties":{"application.process.id":"12","pipewire.access.portal.app_id":"com.spotify.Client"}});
    assert!(out.routes_player(std::slice::from_ref(&flatpak), &spotify, true));
    assert!(!out.routes_player(std::slice::from_ref(&flatpak), &spotify, false));
    let browser = Player {
        pid: 200,
        desktop: "chromium".into(),
    };
    let child = json!({"sink":42,"corked":false,"properties":{"application.process.binary":"chromium","application.process.id":"456"}});
    assert!(out.routes_player(std::slice::from_ref(&child), &browser, true));
    let speakers = json!({"sink":1,"corked":false,"properties":{"application.process.id":"200"}});
    assert!(!out.routes_player(&[child, speakers], &browser, true));
    assert!(!out.routes_player(&[flatpak], &browser, true));
}

#[test]
fn conversation_restores_only_the_original_unchanged_output() {
    use plasmapods::audio::Fade;
    let sink = |index, raw| {
        Sink::select(&[json!({"index":index,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":raw}},"mute":false})],"00:11:22:33:44:55").unwrap()
    };
    let mut fade = Fade::start(&sink(42, 40000), 25).unwrap();
    let mut level = 40000;
    for _ in 0..4 {
        level = fade.step(&sink(42, level)).unwrap();
    }
    assert_eq!(level, 16384);
    fade.target(100);
    assert_eq!(fade.step(&sink(43, level)), None);
    assert_eq!(fade.step(&sink(42, 14000)), None);
    for _ in 0..4 {
        level = fade.step(&sink(42, level)).unwrap();
    }
    assert_eq!(level, 40000);
    assert!(Fade::start(&sink(42, 70000), 25).is_none());
}

#[test]
fn last_removal_pauses_only_when_no_airpod_remains_in_ear() {
    use plasmapods::audio::{PausePolicy, Wear};
    let policy = PausePolicy {
        enabled: true,
        resume: true,
        last_only: true,
    };
    let last = |before, after| Wear::with_policy(before, after, policy);
    assert!(last(None, Some(0)).is_none());
    assert!(last(Some(1), None).is_none());
    assert!(last(Some(2), Some(1)).is_none());
    assert!(matches!(
        last(Some(1), Some(0)),
        Some(Wear::Removed {
            before: 1,
            resume: true
        })
    ));
    assert!(matches!(
        last(Some(2), Some(0)),
        Some(Wear::Removed {
            before: 2,
            resume: true
        })
    ));
    assert!(matches!(last(Some(0), Some(1)), Some(Wear::Reinserted(1))));
    assert!(matches!(
        Wear::with_policy(
            Some(2),
            Some(1),
            PausePolicy {
                enabled: true,
                resume: false,
                last_only: false
            }
        ),
        Some(Wear::Removed {
            before: 2,
            resume: false
        })
    ));
    assert!(
        Wear::with_policy(
            Some(1),
            Some(0),
            PausePolicy {
                enabled: false,
                resume: false,
                last_only: true
            }
        )
        .is_none()
    );
}
