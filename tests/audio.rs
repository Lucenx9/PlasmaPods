use plasmapods::audio::Sink;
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
    let music = stream(42, "345", false);
    assert!(out.routes(std::slice::from_ref(&music), 345));
    assert!(!out.routes(std::slice::from_ref(&music), 346));
    assert!(!out.routes(&[stream(42, "345", true)], 345));
    assert!(!out.routes(&[stream(18, "345", false)], 345));
    assert!(!out.routes(&[music, stream(18, "345", false)], 345));
}
