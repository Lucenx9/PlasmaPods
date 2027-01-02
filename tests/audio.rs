use anyhow::{Context, Result};
use plasmapods::audio::{Conversation, Output, Player, Sink, monitor};
use serde_json::json;
use std::fs;
use tokio::time::{Duration, sleep, timeout};

#[path = "common/pulse.rs"]
#[allow(dead_code)]
mod pulse;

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
fn quiet_conversations_need_only_the_initial_mixer_read() -> Result<()> {
    pulse::isolated(quiet_conversations)
}

#[tokio::main(flavor = "current_thread")]
async fn quiet_conversations() -> Result<()> {
    let pair = "00:11:22:33:44:55".parse()?;
    for level in ["6553\n", "0\n", "9830 4915\n"] {
        fs::write("volume", level)?;
        fs::write("reads", "")?;
        let worker = Conversation::new(pair);
        worker.limit(25, true).await;
        // Make sure shutdown cannot discard the start while it is still queued.
        timeout(Duration::from_secs(3), async {
            while fs::read_to_string("reads").unwrap().is_empty() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        // A settings change ends the conversation. Ignore the late 5% cap.
        for limit in [15, 25, 100, 5] {
            worker.limit(limit, false).await;
            sleep(Duration::from_millis(50)).await;
        }
        worker.shutdown().await;
        assert_eq!(fs::read_to_string("reads")?, "sink\n", "{level}");
        assert!(!fs::exists("written")?);
    }

    // The louder channel is below the first cap but one unit above the second.
    fs::write("volume", "4915 9831\n")?;
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    worker.limit(15, false).await;
    pulse::wait_for("4914 9830").await?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "4915 9831\n");
    Ok(())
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

fn stereo_sink(map: Option<&str>, right: u32) -> Sink {
    let data = json!({
        "index":42, "name":"bluez_output.00_11_22_33_44_55.1", "mute":false,
        "channel_map":map, "volume":{"front-left":{"value":16384},"front-right":{"value":right}}
    });
    Sink::select(&[data], "00:11:22:33:44:55").unwrap()
}

#[test]
fn manual_volume_preserves_balance_when_channel_order_is_unknown() -> Result<()> {
    pulse::isolated(manual_volume)
}

#[tokio::main(flavor = "current_thread")]
async fn manual_volume() -> Result<()> {
    for map in [None, Some("front-left,front-left")] {
        let result = stereo_sink(map, 32768).set("volume", 25).await;
        assert!(!fs::exists("written")?, "unexpected write for {map:?}");
        assert_eq!(result.unwrap_err().to_string(), "Audio output unavailable");
    }

    let sink = stereo_sink(Some("front-right,front-left"), 32768);
    sink.set("volume", 25).await?;
    assert_eq!(fs::read_to_string("volume")?, "16384 8192\n");

    stereo_sink(None, 16384).set("volume", 50).await?;
    assert_eq!(fs::read_to_string("volume")?, "50%\n");
    Ok(())
}

#[test]
fn stereo_fade_requires_a_known_unchanged_channel_order() {
    use plasmapods::audio::Fade;
    let order = Some("front-left,front-right");
    let original = stereo_sink(order, 32768);
    assert_eq!(original.volume, 50);
    let mut fade = Fade::start(&original, 25).unwrap();
    assert_eq!(
        fade.step(&stereo_sink(Some("front-right,front-left"), 32768)),
        None
    );
    assert!(Fade::start(&stereo_sink(None, 32768), 25).is_none());
    assert!(Fade::start(&stereo_sink(Some("front-left,front-left"), 32768), 25).is_none());
    assert!(Fade::start(&stereo_sink(order, 65537), 25).is_none());
}

#[test]
fn unbalanced_fade_accepts_bluetooth_volume_readback() {
    use plasmapods::audio::Fade;
    let sink = |right, left| {
        let data = json!({
            "index":42, "name":"bluez_output.00_11_22_33_44_55.1", "mute":false,
            "properties":{"bluetooth.protocol":"a2dp_sink"}, "channel_map":"front-right,front-left",
            "volume":{"front-left":{"value":left},"front-right":{"value":right}}
        });
        Sink::select(&[data], "00:11:22:33:44:55").unwrap()
    };
    let mut fade = Fade::start(&sink(32768, 16384), 25).unwrap();
    assert_eq!(fade.step(&sink(32768, 16384)), Some(28672));
    // PipeWire sends the louder channel as one 7-bit gain and scales both
    // channels by the reported ratio: 28672 becomes 56/127 and 14336 follows.
    // Float rounding may move the quieter channel by one unit. A larger
    // edit on one channel is a balance change and ends the fade.
    assert_eq!(fade.step(&sink(28898, 14000)), None);
    assert_eq!(fade.step(&sink(28898, 14447)), None);
    assert_eq!(fade.step(&sink(28898, 14448)), Some(24576));
}

#[test]
fn fade_accepts_bluetooth_volume_readback() {
    use plasmapods::audio::Fade;
    let sink = |raw| {
        Sink::select(&[json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1" ,"properties":{"bluetooth.protocol":"a2dp_sink"},"volume":{"left":{"value":raw},"right":{"value":raw}},"mute":false})],"00:11:22:33:44:55").unwrap()
    };
    let quantize = |raw: u32| ((raw * 127 + 32768) / 65536) * 65536 / 127;
    let initial = 40250;
    let mut changed = Fade::start(&sink(initial), 25).unwrap();
    let first = changed.step(&sink(initial)).unwrap();
    assert_eq!(changed.step(&sink(first + 1)), None);
    assert_eq!(changed.step(&sink(quantize(first) + 516)), None);
    let mut level = initial;
    let mut fade = Fade::start(&sink(initial), 25).unwrap();
    for target in [25, 100] {
        fade.target(target);
        for _ in 0..4 {
            level = quantize(fade.step(&sink(level)).expect("fade aborted"));
        }
        assert_eq!(level, if target == 100 { initial } else { 16513 });
    }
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
    assert!(matches!(
        last(Some(0), Some(1)),
        Some(Wear::Reinserted {
            worn: 1,
            in_case: false
        })
    ));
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

#[test]
fn microphone_needs_a_stereo_a2dp_output_for_the_selected_pair() {
    let address = "00:11:22:33:44:55";
    let mut data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","properties":{"api.bluez5.profile":"a2dp-sink"},"volume":{"left":{"value":1},"right":{"value":1}},"mute":false});
    let output =
        |value: &serde_json::Value| Sink::select(std::slice::from_ref(value), address).unwrap();
    for (state, playback) in [
        ("SUSPENDED", "suspended"),
        ("RUNNING", "running"),
        ("IDLE", "idle"),
        ("unexpected", "unknown"),
    ] {
        data["state"] = state.into();
        let out = output(&data);
        assert_eq!(out.playback, playback);
        assert!(out.stereo_a2dp);
    }
    data["properties"]["api.bluez5.profile"] = "headset-head-unit".into();
    assert!(!output(&data).stereo_a2dp);
    assert!(plasmapods::audio::Fade::start(&output(&data), 25).is_none());
    data["properties"]["bluetooth.protocol"] = "a2dp_sink".into();
    assert!(!output(&data).stereo_a2dp);
    data["properties"] = json!({"bluetooth.protocol":"a2dp_sink"});
    assert!(output(&data).stereo_a2dp);
    data["volume"] = json!({"mono":{"value":1}});
    assert!(!output(&data).stereo_a2dp);
}

#[test]
fn identify_spotifast_without_process_metadata() {
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let out = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let player = Player {
        pid: 123,
        desktop: "spotifast".into(),
    };
    let stream = json!({"sink":42,"corked":false,"properties":{
        "application.name":"Spotifast", "application.icon_name":"spotifast", "node.name":"Spotifast"
    }});
    let inputs = std::slice::from_ref(&stream);
    assert!(out.routes_player(inputs, &player, true));
    assert!(!out.routes_player(inputs, &player, false));
    for key in [
        "application.name",
        "application.icon_name",
        "node.name",
        "application.process.id",
        "application.process.binary",
        "application.id",
        "pipewire.access.portal.app_id",
    ] {
        let mut conflict = stream.clone();
        conflict["properties"][key] = "other".into();
        assert!(!out.routes_player(&[conflict], &player, true), "{key}");
    }
}

#[test]
fn match_a_unique_application_id_without_relying_on_display_names() {
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let out = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let player = Player {
        pid: 123,
        desktop: "org.example.Radio.desktop".into(),
    };
    let mut stream = json!({"sink":42,"corked":false,"properties":{
        "application.id":"org.example.Radio", "application.name":"Radio"
    }});
    assert!(out.routes_player(std::slice::from_ref(&stream), &player, true));
    assert!(!out.routes_player(std::slice::from_ref(&stream), &player, false));
    stream["properties"]["pipewire.access.portal.app_id"] = "org.other.Radio".into();
    assert!(!out.routes_player(&[stream], &player, true));
}

#[test]
fn identify_pulseaudio_bluetooth_output_by_exact_address() {
    let sink = json!({"index":8,"name":"bluez_sink.00_11_22_33_44_AA.a2dp_sink",
        "properties":{"bluetooth.protocol":"a2dp_sink","bluetooth.codec":"sbc"},
        "volume":{"left":{"value":32768},"right":{"value":32768}},"mute":false});
    let address = "00:11:22:33:44:aa";
    let out = Sink::select(std::slice::from_ref(&sink), address).expect("PulseAudio sink missing");
    assert_eq!((out.volume, out.codec.as_str()), (50, "SBC"));
    assert!(out.stereo_a2dp);
    let mut other = sink.clone();
    other["name"] = "bluez_output.00_11_22_33_44_AA.1".into();
    assert!(Sink::select(&[sink, other], address).is_none());
}

#[test]
fn desktop_suffix_does_not_change_application_identity() {
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let out = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let player = Player {
        pid: 123,
        desktop: "org.example.Radio".into(),
    };
    for key in ["application.id", "pipewire.access.portal.app_id"] {
        let stream =
            json!({"sink":42,"corked":false,"properties":{(key):"org.example.Radio.desktop"}});
        assert!(
            out.routes_player(std::slice::from_ref(&stream), &player, true),
            "{key}"
        );
        assert!(!out.routes_player(&[stream], &player, false));
    }
}

#[test]
fn a_recreated_stereo_output_counts_as_a_loss() {
    let sink = |index, volume| {
        let data = json!({"index":index,"name":"bluez_output.00_11_22_33_44_55.1","mute":false,
            "properties":{"bluetooth.protocol":"a2dp_sink"},
            "volume":{"left":{"value":volume},"right":{"value":volume}}});
        Sink::select(&[data], "00:11:22:33:44:55")
    };
    let mut output = Output::default();
    for (current, losses) in [
        (sink(42, 40000), 0),
        (sink(42, 50000), 0),
        // The old output can be gone and replaced before the next read.
        (sink(43, 50000), 1),
        (None, 2),
        (sink(44, 50000), 2),
    ] {
        output.update(current);
        assert_eq!(output.stereo_losses, losses);
    }
}

#[test]
fn buffered_sink_changes_share_a_refresh_without_hiding_replacement() -> Result<()> {
    pulse::isolated(|| buffered_changes(&"Event 'change' on sink #42\n".repeat(64), 1))
}

#[test]
fn buffered_sink_changes_span_ignored_stream_events() -> Result<()> {
    const CHANGES: &str = "Event 'change' on sink #42\nEvent 'change' on sink-input #7\n";
    pulse::isolated(|| buffered_changes(&CHANGES.repeat(64), 1))
}

#[test]
fn buffered_server_changes_share_a_refresh() -> Result<()> {
    pulse::isolated(|| buffered_changes(&"Event 'change' on server #4294967295\n".repeat(64), 1))
}

#[test]
fn buffered_changes_stop_at_other_events_and_unterminated_lines() -> Result<()> {
    const BURST: &str = concat!(
        "Event 'change' on sink #42\n",
        "Event 'new' on client #57\n",
        "Event 'change' on sink #42\n",
        "Event 'change' on sink #59\n",
        "Event 'change' on card #1\n",
        "Event 'change' on server #4294967295\n",
        "Event 'remove' on sink #42\n",
        "Event 'new' on sink #42\n",
        "Event 'change' on sink #42\n",
        "Event 'change' on sink #42",
    );
    pulse::isolated(|| buffered_changes(BURST, 8))
}

#[tokio::main(flavor = "current_thread")]
async fn buffered_changes(burst: &str, refreshes: usize) -> Result<()> {
    fs::write("volume", "40000\n")?;
    fs::write("default", "alsa_output.builtin\n")?;
    fs::write("burst", burst)?;
    let mut sink = monitor("00:11:22:33:44:55".parse()?);
    timeout(Duration::from_secs(3), sink.wait_for(Output::stereo)).await??;
    fs::write("index", "43\n")?;
    fs::write("event", "")?;
    // EOF follows the burst. Both replacement and disconnect must count.
    timeout(Duration::from_secs(5), sink.wait_for(|s| s.sink.is_none())).await??;
    assert_eq!(sink.borrow().stereo_losses, 2);
    // One subscription, two startup queries and two queries per refresh.
    assert_eq!(
        fs::read_to_string("calls")?.lines().count(),
        3 + 2 * refreshes
    );
    Ok(())
}

#[test]
fn buffered_changes_still_report_stereo_recovery_on_the_same_sink() -> Result<()> {
    pulse::isolated(buffered_recovery)
}

#[tokio::main(flavor = "current_thread")]
async fn buffered_recovery() -> Result<()> {
    fs::write("volume", "40000\n")?;
    fs::write("default", "alsa_output.builtin\n")?;
    fs::write("burst", "Event 'change' on sink #42\n".repeat(2))?;
    let mut sink = monitor("00:11:22:33:44:55".parse()?);
    timeout(Duration::from_secs(3), sink.wait_for(Output::stereo)).await??;
    fs::write("headset", "20000\n")?;
    fs::write("recover-stereo", "")?;
    fs::write("event", "")?;
    timeout(Duration::from_secs(3), sink.wait_for(|s| s.sink.is_none())).await??;
    // EOF can only count a second loss if the second change restored stereo.
    assert_eq!(sink.borrow().stereo_losses, 2);
    Ok(())
}

#[test]
fn a_retried_read_reports_an_unchanged_output() -> Result<()> {
    pulse::isolated(retried_unchanged_read)
}

#[tokio::main(flavor = "current_thread")]
async fn retried_unchanged_read() -> Result<()> {
    fs::write("volume", "40000\n")?;
    fs::write("default", "alsa_output.builtin\n")?;
    fs::write("fail-default", "")?;
    let mut sink = monitor("00:11:22:33:44:55".parse()?);
    timeout(Duration::from_secs(3), sink.wait_for(Output::stereo)).await??;
    assert!(fs::exists("failed-default")?);
    let before = sink.borrow().sink.clone().unwrap();
    assert_eq!(before.default_output, Some(false));
    // A mixer can undo a widget command before the retry reads the output.
    fs::write("fail-read", "")?;
    fs::write("event", "")?;
    timeout(Duration::from_secs(3), sink.changed()).await??;
    assert!(fs::exists("failed")?);
    assert_eq!(sink.borrow().stereo_losses, 0);
    assert_eq!(sink.borrow().sink.as_ref(), Some(&before));
    Ok(())
}

#[test]
fn a_failed_retry_keeps_the_last_partial_stereo_reading() -> Result<()> {
    pulse::isolated(partial_stereo_read)
}

#[tokio::main(flavor = "current_thread")]
async fn partial_stereo_read() -> Result<()> {
    fs::write("volume", "40000\n")?;
    fs::write("default", "alsa_output.builtin\n")?;
    let mut sink = monitor("00:11:22:33:44:55".parse()?);
    timeout(Duration::from_secs(3), sink.wait_for(Output::stereo)).await??;
    // Both partial reads see stereo, but the volume changes before the retry.
    fs::write("volume", "16384\n")?;
    fs::write("fail-default-twice", "32768\n")?;
    fs::write("event", "")?;
    timeout(Duration::from_secs(3), sink.changed()).await??;
    assert!(fs::exists("failed")?);
    let output = sink.borrow();
    assert_eq!(output.stereo_losses, 0);
    let current = output.sink.as_ref().context("lost stereo output")?;
    assert_eq!(current.volume, 50);
    assert_eq!(current.default_output, None);
    Ok(())
}

#[test]
fn the_default_output_recovers_without_another_mixer_event() -> Result<()> {
    pulse::isolated(recover_default_output)
}

#[tokio::main(flavor = "current_thread")]
async fn recover_default_output() -> Result<()> {
    let default_output = |o: &Output| o.sink.as_ref().and_then(|s| s.default_output);
    fs::write("volume", "32768\n")?;
    let mut output = monitor("00:11:22:33:44:55".parse()?);
    timeout(Duration::from_secs(3), output.wait_for(Output::stereo)).await??;
    assert_eq!(default_output(&output.borrow()), None);
    fs::write("default", "bluez_output.00_11_22_33_44_55.1\n")?;
    // Skip the retry delay, then give the fake mixer real time to respond.
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(10)).await;
    tokio::time::resume();
    let recovered = output.wait_for(|o| default_output(o) == Some(true));
    timeout(Duration::from_secs(3), recovered)
        .await
        .context("the default output did not recover without another mixer event")??;
    assert_eq!(output.borrow().stereo_losses, 0);
    Ok(())
}

#[test]
fn a_failed_output_read_is_not_a_lost_output() -> Result<()> {
    pulse::isolated(failed_output_read)
}

#[tokio::main(flavor = "current_thread")]
async fn failed_output_read() -> Result<()> {
    let recovered = async |sink: &mut tokio::sync::watch::Receiver<Output>| {
        let stereo = sink.wait_for(Output::stereo);
        timeout(Duration::from_secs(3), stereo).await?.map(drop)?;
        anyhow::Ok(())
    };
    fs::write("volume", "40000\n")?;
    fs::write("fail-read", "")?;
    // PulseAudio may send no event after the first read fails.
    let mut sink = monitor("00:11:22:33:44:55".parse()?);
    recovered(&mut sink).await.context("first read")?;

    fs::remove_file("failed")?;
    fs::write("volume", "50000\n")?;
    fs::write("event", "")?;
    timeout(Duration::from_secs(3), async {
        while sink.borrow().sink.as_ref().is_none_or(|s| s.volume != 76) {
            sink.changed().await?;
        }
        anyhow::Ok(())
    })
    .await
    .context("read after an event")??;
    assert!(fs::exists("failed")?);
    // HD microphone capture stops on every counted loss.
    assert_eq!(sink.borrow().stereo_losses, 0);

    fs::write("gone", "")?;
    let missing = sink.wait_for(|output| output.sink.is_none());
    timeout(Duration::from_secs(3), missing).await??;
    assert_eq!(sink.borrow().stereo_losses, 1);
    Ok(())
}
