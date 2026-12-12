use plasmapods::audio::Sink;
use serde_json::json;

#[test]
fn match_the_exact_airpods_sink_not_the_first_or_default() {
    let list = [
        json!({"name":"alsa_output.builtin"}),
        json!({"name":"bluez_output.00_11_22_33_44_55_66.1"}),
        json!({"name":"bluez_output.00_11_22_33_44_55.1","properties":{"api.bluez5.codec":"aac"},
            "volume":{"front-left":{"value":32768}},"mute":true}),
    ];
    let out = Sink::select(&list, "00:11:22:33:44:55").unwrap();
    assert_eq!((out.volume, out.muted), (50, true));
    assert_eq!(out.codec, "AAC");
    assert!(Sink::select(&list, "00:11:22:33:44:56").is_none());
}
