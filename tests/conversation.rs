use anyhow::{Context, Result};
use plasmapods::audio::{Conversation, ConversationPolicy, Playback, Sink, Wear};
use std::fs;
use tokio::time::{Duration, sleep, timeout};

#[path = "common/pulse.rs"]
mod pulse;
use pulse::wait_for;

async fn check_output_controls(pair: bluer::Address) -> Result<()> {
    // The mixer takes right, left even though the JSON object lists left first.
    fs::write("volume", "32768 16384\n")?;
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    wait_for("16384 8192").await.context("stereo cap")?;
    worker.limit(100, false).await;
    wait_for("32768 16384").await?;
    worker.relative(25, true).await;
    wait_for("8192 4096").await?;
    fs::write("volume", "8192 3500\n")?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "8192 3500\n");

    // A one-channel edit may land exactly on a 7-bit volume step.
    fs::write("volume", "33026 16384\n")?;
    let worker = Conversation::new(pair);
    worker.relative(50, true).await;
    wait_for("16513 8192").await?;
    fs::write("volume", "16513 8257\n")?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "16513 8257\n");

    // A successful slider edit wins even when it matches the temporary cap.
    fs::write("volume", "32768 16384\n")?;
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    wait_for("16384 8192").await?;
    worker.set_volume(25).await?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "16384 8192\n");

    // The widget slider keeps a manual balance instead of resetting it.
    for levels in ["32768 16384\n", "81920 40960\n"] {
        fs::write("volume", levels)?;
        Sink::find(pair).await?.set("volume", 25).await?;
        assert_eq!(fs::read_to_string("volume")?, "16384 8192\n");
    }
    let sink = Sink::monitored(pair).await?.context("missing")?;
    assert_eq!(sink.volume, 25);
    sink.set("mute", 1).await?;
    assert!(Sink::monitored(pair).await?.context("missing")?.muted);
    sink.set("mute", 0).await?;
    assert!(!Sink::monitored(pair).await?.context("missing")?.muted);

    fs::write("volume", "0 32768\n")?;
    let worker = Conversation::new(pair);
    worker.relative(50, true).await;
    wait_for("0 16384").await?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "0 32768\n");
    Ok(())
}

async fn wait_for_missing_output() -> Result<()> {
    timeout(Duration::from_secs(3), async {
        while !std::path::Path::new("observed-missing").exists() {
            sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .context("worker did not observe the missing output")
}

async fn check_restore_after_reconnect(pair: bluer::Address) -> Result<()> {
    fs::write("volume", "32768\n")?;
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    wait_for("16384").await?;
    // The link drops with the volume lowered, so the output is gone at teardown.
    fs::write("gone", "")?;
    let worker = Conversation::after_restore(pair, Some(worker.finish()));
    wait_for_missing_output().await?;
    assert_eq!(fs::read_to_string("volume")?, "16384\n");
    // After the reconnect the output returns with a new index and the lowered level.
    // The first restore write fails, so the next check retries it.
    fs::write("index", "43\n")?;
    fs::write("fail-write", "")?;
    fs::remove_file("gone")?;
    wait_for("32768").await.context("restore after reconnect")?;
    worker.shutdown().await;
    for marker in ["fail-write", "failed"] {
        fs::remove_file(marker)?;
    }

    // A different level after the reconnect is a manual choice. Leave it.
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    wait_for("16384").await?;
    fs::write("gone", "")?;
    let worker = Conversation::after_restore(pair, Some(worker.finish()));
    fs::write("volume", "20000\n")?;
    fs::remove_file("gone")?;
    sleep(Duration::from_millis(1200)).await;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "20000\n");
    fs::remove_file("index")?;
    Ok(())
}

// The output can vanish before the link drops. A status update while it is
// missing must keep the lowered level for its return or the next connection.
async fn check_output_vanishing_mid_fade(pair: bluer::Address) -> Result<()> {
    for reconnect in [false, true] {
        fs::write("volume", "32768\n")?;
        let mut worker = Conversation::new(pair);
        worker.limit(25, true).await;
        wait_for("16384").await?;
        if fs::exists("observed-missing")? {
            fs::remove_file("observed-missing")?;
        }
        fs::write("gone", "")?;
        worker.limit(100, false).await;
        wait_for_missing_output().await?;
        if reconnect {
            worker = Conversation::after_restore(pair, Some(worker.finish()));
            fs::write("index", "43\n")?;
        }
        assert_eq!(fs::read_to_string("volume")?, "16384\n");
        fs::remove_file("gone")?;
        wait_for("32768")
            .await
            .with_context(|| format!("restore after the output returned, reconnect={reconnect}"))?;
        worker.shutdown().await;
    }
    fs::remove_file("index")?;
    Ok(())
}

#[test]
fn conversation_uses_only_the_matching_sink() -> Result<()> {
    pulse::isolated(exercise)
}

#[tokio::main(flavor = "current_thread")]
async fn exercise() -> Result<()> {
    let pair = "00:11:22:33:44:55".parse()?;
    check_output_controls(pair).await?;
    check_restore_after_reconnect(pair).await?;
    check_output_vanishing_mid_fade(pair).await?;
    fs::write("volume", "40000\n")?;
    fs::write("default", "alsa_output.builtin\n")?;
    let sink = Sink::monitored(pair).await?.context("missing")?;
    assert_eq!(sink.default_output, Some(false));
    assert!(sink.set("output", 0).await.is_err());
    assert!(Sink::find("00:11:22:33:44:56".parse()?).await.is_err());
    assert_eq!(fs::read_to_string("default")?, "alsa_output.builtin\n");
    sink.set("output", 1).await?;
    let sink = Sink::monitored(pair).await?.context("missing")?;
    assert_eq!(sink.default_output, Some(true));
    check_change_during_route_check(pair, "Pause").await?;
    check_change_during_route_check(pair, "Next").await?;
    check_moved_player(pair).await?;
    check_browser_reinsertion(pair).await?;
    check_active_app(pair).await?;
    check_stalled_player(pair).await?;
    let worker = Conversation::new(pair);
    check_conversation_terminals(&worker).await?;
    check_speech_pause(&worker).await?;
    for terminal in [8, 9] {
        check_no_speech_resume(&worker, true, &[terminal, 6]).await?;
    }
    check_no_speech_resume(&worker, false, &[2, 3, 0x0b, 4, 8, 9]).await?;
    check_no_speech_resume(&worker, false, &[2, 7, 8, 9]).await?;
    check_resume_route(pair).await?;
    check_reinsertion(pair, &[2, 1, 2]).await?;
    check_reinsertion(pair, &[2, 1, 0, 1, 2]).await?;
    fs::write("quantize", "")?;
    fs::write("volume", "40250\n")?;
    worker.limit(25, true).await;
    wait_for("16513").await?;
    worker.limit(100, false).await;
    wait_for("40250").await?;
    fs::remove_file("quantize")?;
    fs::write("volume", "40000\n")?;
    worker.relative(25, true).await;
    wait_for("10000").await?;
    worker.relative(15, false).await;
    wait_for("6000").await?;
    // A settings change ends the fade. Late updates from that speech must be ignored.
    worker.limit(100, false).await;
    worker.limit(15, false).await;
    wait_for("40000").await?;
    worker.limit(25, true).await;
    wait_for("16384").await?;
    worker.limit(15, false).await;
    wait_for("9830").await?;
    worker.limit(100, false).await;
    wait_for("40000").await?;
    worker.limit(25, true).await;
    wait_for("16384").await?;
    fs::write("volume", "12500\n")?;
    worker.limit(100, false).await;
    sleep(Duration::from_millis(350)).await;
    assert_eq!(fs::read_to_string("volume")?, "12500\n");
    worker.limit(15, true).await;
    wait_for("9830").await?;
    worker.shutdown().await;
    assert_eq!(
        fs::read_to_string("volume")?,
        "12500\n",
        "shutdown left volume attenuated"
    );
    Ok(())
}

fn speech_report(policy: ConversationPolicy, status: u8) -> Option<plasmapods::audio::Speech> {
    let device = plasmapods::Device {
        model: plasmapods::Model::lookup("A3048"),
        ..Default::default()
    };
    let frame = [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    policy.speech(&device, &frame)
}

async fn check_conversation_terminals(worker: &Conversation) -> Result<()> {
    let policy = ConversationPolicy {
        mode: 1,
        volume: 25,
        resume: false,
    };
    for terminal in [8, 9] {
        for status in [1, 2, 3, terminal] {
            let speech = speech_report(policy, status).context("missing conversation level")?;
            worker.relative(speech.limit, speech.start).await;
            if status == 2 {
                wait_for("6000").await?;
            }
        }
        wait_for("40000")
            .await
            .with_context(|| format!("volume stayed low after status {terminal}"))?;
    }
    Ok(())
}

fn native_streams() -> serde_json::Value {
    use serde_json::json;
    json!([{"index":7,"sink":42,"corked":false,"properties":{
        "application.icon_name":"com.example.Music","application.name":"Music","node.name":"Music"
    }}])
}

async fn check_stalled_player(pair: bluer::Address) -> Result<()> {
    use plasmapods::audio::active_app;
    let (mut daemon, player, bus, _calls) = mpris::setup(true).await?;
    let transport = mpris_checks::transport(&player).await?;
    let mut empty_ids = native_streams();
    empty_ids[0]["properties"]["pipewire.access.portal.app_id"] = "".into();
    empty_ids[0]["properties"]["application.id"] = "".into();
    fs::write("streams", format!("{empty_ids}\n"))?;
    assert_eq!(
        active_app(&bus, pair).await?.as_deref(),
        Some("com.example.Music")
    );
    let _hold = transport.get_mut().await;
    let failure = timeout(Duration::from_secs(3), active_app(&bus, pair))
        .await?
        .unwrap_err();
    assert!(failure.is::<tokio::time::error::Elapsed>());
    let game = serde_json::json!([{"sink":42,"corked":false,"properties":{"application.process.binary":"game"}}]);
    fs::write("streams", format!("{game}\n"))?;
    assert_eq!(active_app(&bus, pair).await?.as_deref(), Some("game"));
    daemon.kill().await?;
    Ok(())
}

// Keeps playback awake for the HD microphone. It is not an app.
fn silence() -> serde_json::Value {
    serde_json::json!({"index":9,"sink":42,"corked":false,"properties":{
        "node.name":"PlasmaPods_Silence","application.name":"PlasmaPods"
    }})
}

async fn check_active_app(pair: bluer::Address) -> Result<()> {
    use plasmapods::audio::active_app;
    use serde_json::json;
    let (mut daemon, player, bus, _calls) = mpris::setup(true).await?;
    let mut conflict = native_streams();
    conflict[0]["properties"]["node.name"] = "Other".into();
    let mut unverified = native_streams();
    unverified[0]["properties"]["application.process.id"] = "123".into();
    let music = json!({"sink":42,"corked":false,"properties":{
        "pipewire.access.portal.app_id":"org.example.Music.desktop",
        "application.process.binary":"sandbox"
    }});
    let game = json!({"sink":42,"corked":false,"properties":{"application.process.binary":"game"}});
    let other =
        json!({"sink":19,"corked":false,"properties":{"application.process.binary":"movie"}});
    let idle = json!({"sink":42,"corked":true});
    let unknown = json!({"sink":42,"corked":false,"properties":{"application.name":"Movie"}});
    let remote =
        json!({"sink":42,"corked":false,"properties":{"application.process.binary":"kdeconnectd"}});
    for (streams, expected) in [
        (
            json!([music, other, idle, music]),
            Some("org.example.Music"),
        ),
        (json!([game]), Some("game")),
        (json!([silence(), game]), Some("game")),
        (native_streams(), Some("com.example.Music")),
        (conflict, None),
        (unverified, None),
        (json!([music, game]), None),
        (json!([game, unknown]), None),
        (json!([game, {"corked":false}]), None),
        (json!([idle, other]), None),
        (json!([remote]), None),
    ] {
        fs::write("streams", format!("{streams}\n"))?;
        let observed = active_app(&bus, pair).await;
        if streams == json!([idle, other]) || expected.is_some() {
            assert_eq!(observed?.as_deref(), expected);
        } else {
            assert!(observed.is_err(), "ambiguous audio must not rearm the rule");
        }
    }
    fs::write("streams", format!("{}\n", native_streams()))?;
    bus.call_method(
        Some("org.mpris.MediaPlayer2.Example"),
        "/org/mpris/MediaPlayer2",
        Some("org.mpris.MediaPlayer2.Player"),
        "Pause",
        &(),
    )
    .await?;
    assert!(
        active_app(&bus, pair).await.is_err(),
        "a paused player cannot confirm a profile"
    );
    player
        .release_name("org.mpris.MediaPlayer2.Example")
        .await?;
    player
        .release_name("org.mpris.MediaPlayer2.Example.instance1")
        .await?;
    assert!(
        active_app(&bus, pair).await.is_err(),
        "labels alone must not trigger a profile"
    );
    daemon.kill().await?;
    Ok(())
}

#[path = "common/mpris.rs"]
mod mpris;
#[path = "common/mpris_checks.rs"]
mod mpris_checks;

async fn check_no_speech_resume(worker: &Conversation, resume: bool, reports: &[u8]) -> Result<()> {
    let policy = ConversationPolicy {
        mode: 2,
        volume: 0,
        resume,
    };
    let (mut daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut playback = Playback::default();
    let mut inputs = native_streams();
    fs::write("streams", format!("{inputs}\n"))?;
    playback
        .conversation(
            &bus,
            worker,
            speech_report(policy, 1).context("missing speech start")?,
        )
        .await?;
    assert_eq!(calls.try_recv()?, "Pause");
    inputs[0]["corked"] = true.into();
    fs::write("streams", format!("{inputs}\n"))?;
    for &status in reports {
        if let Some(speech) = speech_report(policy, status) {
            playback.conversation(&bus, worker, speech).await?;
        }
    }
    mpris_checks::assert_no_call(&mut calls, "speech reports").await;
    daemon.kill().await?;
    Ok(())
}

async fn check_speech_pause(worker: &Conversation) -> Result<()> {
    use plasmapods::audio::Speech;
    let (mut daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut playback = Playback::default();
    let start = Speech {
        mode: 2,
        limit: 1,
        start: true,
        resume: true,
    };
    let update = Speech {
        start: false,
        ..start
    };
    let end = Speech {
        limit: 100,
        ..update
    };
    // A transient stream lookup failure must not consume the next speech start.
    fs::write("streams", "invalid\n")?;
    assert!(playback.conversation(&bus, worker, start).await.is_err());
    pulse::music_stream(false)?;
    playback.conversation(&bus, worker, update).await?;
    assert!(calls.try_recv().is_err());
    playback.conversation(&bus, worker, start).await?;
    assert_eq!(calls.try_recv().ok(), Some("Pause"), "missed speech pause");
    pulse::music_stream(true)?;
    playback.conversation(&bus, worker, start).await?;
    playback.conversation(&bus, worker, end).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), calls.recv()).await?,
        Some("Play")
    );
    pulse::music_stream(false)?;
    playback.conversation(&bus, worker, start).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    playback.cancel_conversation();
    playback.conversation(&bus, worker, end).await?;
    mpris_checks::assert_no_call(&mut calls, "cancelled conversation").await;
    assert_eq!(fs::read_to_string("volume")?, "40000\n");
    daemon.kill().await?;
    Ok(())
}

async fn check_change_during_route_check(pair: bluer::Address, action: &str) -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static READS: AtomicUsize = AtomicUsize::new(0);
    static PLAYING: tokio::sync::Notify = tokio::sync::Notify::const_new();
    READS.store(0, Ordering::Relaxed);
    let (mut daemon, player, bus, mut calls) = mpris::setup_with_status(true, || {
        if READS.fetch_add(1, Ordering::Relaxed) == 1 {
            PLAYING.notify_one();
        }
    })
    .await?;
    let mut playback = Playback::default();
    fs::write("streams", format!("{}\n", native_streams()))?;
    let removal = Wear::Removed {
        before: 2,
        resume: false,
    };
    // The user changes playback while the second Playing reply is in flight.
    let mut wear = std::pin::pin!(playback.wear(&bus, pair, removal));
    tokio::select! {
        biased;
        _ = PLAYING.notified() => {}
        _ = &mut wear => panic!("missing status check"),
    }
    if action == "Pause" {
        bus.call_method(
            Some("org.mpris.MediaPlayer2.Example"),
            "/org/mpris/MediaPlayer2",
            Some("org.mpris.MediaPlayer2.Player"),
            "Pause",
            &(),
        )
        .await?;
        assert_eq!(calls.try_recv()?, "Pause");
    } else {
        let transport = mpris_checks::transport(&player).await?;
        let mut player = transport.get_mut().await;
        player.track = Some("/track/2");
        player.metadata_changed(transport.signal_emitter()).await?;
    }
    wear.await?;
    assert_eq!(
        calls.try_recv().ok(),
        (action == "Next").then_some("Pause"),
        "{action} during route check"
    );
    daemon.kill().await?;
    Ok(())
}

fn move_stream_on_status() {
    if std::path::Path::new("moved").exists() {
        fs::rename("moved", "streams").unwrap();
    }
}

#[test]
fn profile_requires_the_same_playing_app() -> Result<()> {
    pulse::isolated(profile_changes)
}

#[tokio::main(flavor = "current_thread")]
async fn profile_changes() -> Result<()> {
    fs::write("volume", "40000\n")?;
    for change in ["app", "pause"] {
        check_profile_change(change).await?;
    }
    Ok(())
}

async fn check_profile_change(change: &str) -> Result<()> {
    static PLAYING: tokio::sync::Notify = tokio::sync::Notify::const_new();
    let (_daemon, player, bus, _calls) =
        mpris::setup_with_status(true, || PLAYING.notify_waiters()).await?;
    fs::write("streams", format!("{}\n", native_streams()))?;
    let pair = "00:11:22:33:44:55".parse()?;
    // Hold the lookup at its first Playing reply while the same stream stays uncorked.
    let mut lookup = std::pin::pin!(plasmapods::audio::active_app(&bus, pair));
    tokio::select! {
        biased;
        _ = PLAYING.notified() => {}
        _ = &mut lookup => panic!("missing status check"),
    }
    let path = "/org/mpris/MediaPlayer2";
    if change == "pause" {
        let transport = mpris_checks::transport(&player).await?;
        let mut player = transport.get_mut().await;
        player.playing = false;
        player
            .playback_status_changed(transport.signal_emitter())
            .await?;
    } else {
        let desktop = player
            .object_server()
            .interface::<_, mpris::Desktop>(path)
            .await?;
        let mut app = desktop.get_mut().await;
        app.entry = "com.example.Video";
        app.desktop_entry_changed(desktop.signal_emitter()).await?;
        fs::write(
            "streams",
            format!("{}\n", native_streams()).replace("Music", "Video"),
        )?;
    }
    let app = lookup.await;
    assert!(app.is_err(), "stale match after {change}: {app:?}");
    Ok(())
}

async fn check_profile_route(
    bus: &zbus::Connection,
    pair: bluer::Address,
    speakers: &serde_json::Value,
) -> Result<()> {
    use plasmapods::audio::active_app;

    let mut muted = native_streams();
    muted[0]["mute"] = true.into();
    let mut replaced = native_streams();
    replaced[0]["index"] = 8.into();
    for changed in [speakers, &muted, &replaced] {
        fs::write("streams", format!("{}\n", native_streams()))?;
        fs::write("moved", format!("{changed}\n"))?;
        let app = active_app(bus, pair).await;
        assert_eq!(fs::read_to_string("streams")?, format!("{changed}\n"));
        assert!(app.is_err(), "stale AirPods profile match: {app:?}");
    }
    let mut mix = serde_json::json!([
        native_streams()[0],
        {"index":8, "sink":42, "corked":false, "mute":true}
    ]);
    fs::write("streams", format!("{mix}\n"))?;
    assert_eq!(
        active_app(bus, pair).await?.as_deref(),
        Some("com.example.Music")
    );
    // The second stream becomes audible while MPRIS confirms the first.
    mix[1]["mute"] = false.into();
    fs::write("moved", format!("{mix}\n"))?;
    assert!(active_app(bus, pair).await.is_err());
    Ok(())
}

const REMOVE_FOR_RESUME: Wear = Wear::Removed {
    before: 2,
    resume: true,
};
const REINSERTED: Wear = Wear::Reinserted {
    worn: 2,
    in_case: false,
};

async fn check_moved_player(pair: bluer::Address) -> Result<()> {
    use plasmapods::Press;

    let (mut daemon, _player, bus, mut calls) =
        mpris::setup_with_status(true, move_stream_on_status).await?;
    let mut playback = Playback::default();
    let mut speakers = native_streams();
    speakers[0]["sink"] = 19.into();
    check_profile_route(&bus, pair, &speakers).await?;
    for (action, press) in [
        ("removal", None),
        ("double press", Some(Press::Double)),
        ("triple press", Some(Press::Triple)),
    ] {
        fs::write("streams", format!("{}\n", native_streams()))?;
        fs::write("moved", format!("{speakers}\n"))?;
        if let Some(press) = press {
            playback.skip(&bus, pair, press).await?;
        } else {
            playback.wear(&bus, pair, REMOVE_FOR_RESUME).await?;
        }
        assert_eq!(fs::read_to_string("streams")?, format!("{speakers}\n"));
        assert!(
            timeout(Duration::from_millis(150), calls.recv())
                .await
                .is_err(),
            "controlled speakers on {action}"
        );
    }
    fs::write("streams", format!("{}\n", native_streams()))?;
    for (press, expected) in [(Press::Double, "Next"), (Press::Triple, "Previous")] {
        playback.skip(&bus, pair, press).await?;
        assert_eq!(
            timeout(Duration::from_secs(1), calls.recv()).await?,
            Some(expected)
        );
    }
    daemon.kill().await?;
    Ok(())
}

async fn check_resume_route(pair: bluer::Address) -> Result<()> {
    use serde_json::json;

    let (mut daemon, _player, bus, mut calls) =
        mpris::setup_with_status(true, move_stream_on_status).await?;
    let route = |sink, corked| {
        let input = json!([{"index":7,"sink":sink,"corked":corked,"properties":{"pipewire.access.portal.app_id":"com.example.Music"}}]);
        format!("{input}\n")
    };
    fs::write("streams", route(42, false))?;
    let mut playback = Playback::default();
    playback.wear(&bus, pair, REMOVE_FOR_RESUME).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    fs::write("streams", route(42, true))?;
    fs::write("moved", route(19, true))?;
    playback.wear(&bus, pair, REINSERTED).await?;
    assert_eq!(fs::read_to_string("streams")?, route(19, true));
    assert!(
        timeout(Duration::from_millis(200), calls.recv())
            .await
            .is_err(),
        "Play sent after the paused stream moved to the speakers"
    );
    daemon.kill().await?;
    Ok(())
}

async fn check_browser_reinsertion(pair: bluer::Address) -> Result<()> {
    use serde_json::json;

    let (mut daemon, browser, bus, mut calls) = mpris::setup(true).await?;
    browser
        .request_name(format!(
            "org.mpris.MediaPlayer2.chromium.instance{}",
            std::process::id()
        ))
        .await?;
    let mut playback = Playback::default();
    let video = json!({"index":7,"sink":42,"corked":false,"properties":{
        "application.process.id": std::process::id().to_string()
    }});
    fs::write("streams", format!("[{video}]\n"))?;
    playback.wear(&bus, pair, REMOVE_FOR_RESUME).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    // Chromium reports Paused while the mixer still feeds silence to the same input.
    playback.wear(&bus, pair, REINSERTED).await?;
    assert_eq!(
        timeout(Duration::from_secs(1), calls.recv())
            .await
            .expect("missing Play after reinsertion"),
        Some("Play")
    );
    playback.wear(&bus, pair, REMOVE_FOR_RESUME).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    let other = json!({"index":8,"sink":19,"corked":false});
    fs::write("streams", format!("[{video},{other}]\n"))?;
    playback.wear(&bus, pair, REINSERTED).await?;
    mpris_checks::assert_no_call(&mut calls, "reinsertion with another stream").await;
    daemon.kill().await?;
    Ok(())
}

async fn check_reinsertion(pair: bluer::Address, worn: &[u8]) -> Result<()> {
    let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let transport = mpris_checks::transport(&player).await?;
    transport
        .get()
        .await
        .delay_confirmation
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let mut playback = Playback::default();
    let mut streams = native_streams();
    fs::write("streams", format!("{streams}\n"))?;
    for (step, counts) in worn.windows(2).enumerate() {
        let change = Wear::change(Some(counts[0]), Some(counts[1]), true, true).unwrap();
        playback.wear(&bus, pair, change).await?;
        if step == 0 {
            assert_eq!(calls.try_recv()?, "Pause");
            streams[0]["corked"] = true.into();
            fs::write("streams", format!("{streams}\n"))?;
        } else if counts[1] < worn[0] {
            assert!(
                timeout(Duration::from_millis(100), calls.recv())
                    .await
                    .is_err(),
                "resumed before both AirPods were back in ear"
            );
        }
    }
    assert_eq!(
        timeout(Duration::from_secs(1), calls.recv())
            .await
            .expect("missing Play after reinsertion"),
        Some("Play")
    );
    daemon.kill().await?;
    Ok(())
}

#[test]
fn conversation_recovers_from_a_transient_mixer_error() -> Result<()> {
    pulse::isolated(mixer_error)
}

#[tokio::main(flavor = "current_thread")]
async fn mixer_error() -> Result<()> {
    fs::write("volume", "40000\n")?;
    for slider in [false, true] {
        for failure in ["fail-write", "fail-read"] {
            let worker = lower_volume().await?;
            fs::write(failure, "")?;
            if slider {
                assert!(worker.set_volume(45).await.is_err());
            }
            worker.limit(100, false).await;
            wait_for("40000")
                .await
                .with_context(|| format!("volume stayed low after {failure}, slider={slider}"))?;
            worker.shutdown().await;
            fs::remove_file("failed")?;
            fs::remove_file(failure)?;
        }
    }
    // A failed write during shutdown races with a manual volume change.
    let worker = lower_volume().await?;
    fs::write("manual", "")?;
    fs::write("fail-write", "")?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "12500\n");
    Ok(())
}

async fn lower_volume() -> Result<Conversation> {
    let worker = Conversation::new("00:11:22:33:44:55".parse()?);
    worker.limit(25, true).await;
    wait_for("16384").await?;
    Ok(worker)
}

#[test]
fn repeated_mixer_failure_before_output_loss_restores_on_return() -> Result<()> {
    pulse::isolated(repeated_mixer_failure)
}

#[tokio::main(flavor = "current_thread")]
async fn repeated_mixer_failure() -> Result<()> {
    fs::write("volume", "40000\n")?;
    let worker = lower_volume().await?;
    fs::write("fail-write", "")?;
    fs::write("vanish-on-retry", "")?;
    worker.limit(100, false).await;
    // The failed write can still be in flight when the output disappears.
    wait_for_missing_output().await?;
    fs::remove_file("vanish-on-retry")?;
    fs::write("index", "43\n")?;
    fs::remove_file("gone")?;
    wait_for("40000")
        .await
        .context("repeated mixer failure left the volume lowered")?;
    worker.shutdown().await;
    Ok(())
}

#[test]
fn a_call_in_the_headset_profile_keeps_the_stereo_volume_to_restore() -> Result<()> {
    pulse::isolated(headset_profile)
}

// An app that opens the Bluetooth microphone replaces the stereo output. When the
// call ends, WirePlumber brings it back at the level it last had.
#[tokio::main(flavor = "current_thread")]
async fn headset_profile() -> Result<()> {
    for seen_by in ["worker", "slider", "nobody"] {
        fs::write("volume", "40000\n")?;
        let _ = fs::remove_file("index");
        let worker = lower_volume().await?;
        fs::write("headset", "30000\n")?;
        fs::write("index", "43\n")?;
        match seen_by {
            "worker" => {
                worker.limit(100, false).await;
                sleep(Duration::from_millis(300)).await;
                assert_eq!(fs::read_to_string("headset")?, "30000\n");
            }
            "slider" => {
                // PulseAudio renames the output. The slider can be the only one to see it.
                fs::write("name", "bluez_sink.00_11_22_33_44_55.handsfree_head_unit\n")?;
                worker.set_volume(50).await?;
                assert_eq!(fs::read_to_string("headset")?, "32768\n");
            }
            // A short call can end before anything reads the mixer.
            _ => {}
        }
        fs::write("index", "44\n")?;
        fs::remove_file("headset")?;
        let _ = fs::remove_file("name");
        worker.limit(100, false).await;
        wait_for("40000")
            .await
            .with_context(|| format!("volume stayed low after a call seen by {seen_by}"))?;
        worker.shutdown().await;
    }

    // Speech that starts during a call must not lower the voices in it. The stereo
    // output replaces the headset one before the volume could be restored.
    fs::write("headset", "60000\n")?;
    let worker = Conversation::new("00:11:22:33:44:55".parse()?);
    worker.limit(25, true).await;
    worker.relative(25, true).await;
    sleep(Duration::from_millis(400)).await;
    assert_eq!(fs::read_to_string("headset")?, "60000\n");
    worker.shutdown().await;
    fs::remove_file("headset")?;
    Ok(())
}

/// Wait until the mixer has only `left` refusals to go.
async fn wait_for_refusals(left: u32) -> Result<()> {
    timeout(Duration::from_secs(3), async {
        while fs::read_to_string("refuse").unwrap_or_default().trim() != left.to_string() {
            sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .with_context(|| format!("the mixer never got down to {left} refusals"))
}

#[test]
fn a_failing_mixer_leaves_no_volume_lowered() -> Result<()> {
    pulse::isolated(failing_mixer)
}

#[tokio::main(flavor = "current_thread")]
async fn failing_mixer() -> Result<()> {
    let pair = "00:11:22:33:44:55".parse()?;
    for phase in [
        "restoring",
        "replacing the output",
        "lowering",
        "reconnecting",
        "stopping",
    ] {
        fs::write("volume", "40000\n")?;
        let mut worker = lower_volume().await?;
        // The output never goes away. It refuses the write and its immediate retry.
        fs::write("refuse", "2\n")?;
        match phase {
            "restoring" => worker.limit(100, false).await,
            "replacing the output" => {
                fs::write("replacement", "43\n")?;
                worker.limit(100, false).await;
            }
            "lowering" => {
                worker.limit(15, false).await;
                wait_for("9830").await.context("gave up while lowering")?;
                worker.limit(100, false).await;
            }
            "reconnecting" => worker = Conversation::after_restore(pair, Some(worker.finish())),
            _ => {
                // The service stops between two attempts.
                fs::write("refuse", "3\n")?;
                worker.limit(100, false).await;
                wait_for_refusals(0).await?;
                worker.shutdown().await;
                assert_eq!(fs::read_to_string("volume")?, "40000\n", "{phase}");
                continue;
            }
        }
        wait_for("40000")
            .await
            .with_context(|| format!("volume stayed low after {phase}"))?;
        worker.shutdown().await;
    }
    // A slider change fails to find the output, which returns under a new index.
    let worker = lower_volume().await?;
    fs::write("index", "44\n")?;
    fs::write("fail-read", "")?;
    assert!(worker.set_volume(50).await.is_err());
    worker.limit(100, false).await;
    wait_for("40000")
        .await
        .context("the failed slider change lost the original level")?;
    worker.shutdown().await;

    // Connections that end while the first restore still waits for the mixer add
    // no tries of their own. The next connection still knows the original level.
    let mut worker = lower_volume().await?;
    fs::write("hold-read", "")?;
    for _ in 0..2 {
        worker = Conversation::after_restore(pair, Some(worker.finish()));
        worker.limit(15, true).await;
    }
    let mut restore = worker.finish();
    let carried = timeout(Duration::from_secs(6), &mut restore)
        .await
        .context("each connection tried again")??;
    fs::remove_file("hold-read")?;
    let ended = tokio::spawn(async { carried });
    let worker = Conversation::after_restore(pair, Some(ended));
    wait_for("40000")
        .await
        .context("the original level was not carried over")?;
    worker.shutdown().await;
    check_written(40000)
}

fn check_written(highest: u32) -> Result<()> {
    for level in fs::read_to_string("written")?.lines() {
        assert!(level.parse::<u32>()? <= highest, "raised to {level}");
    }
    Ok(())
}

#[test]
fn a_retried_restore_respects_newer_choices() -> Result<()> {
    pulse::isolated(newer_choices)
}

#[tokio::main(flavor = "current_thread")]
async fn newer_choices() -> Result<()> {
    // A manual level and another output of the same pair, while the mixer fails.
    // Speech that starts before the next attempt must not lower either of them.
    let other = "bluez_output.00_11_22_33_44_55.2\n";
    for (file, choice, level, speech) in [
        ("volume", "12500\n", "12500\n", false),
        ("volume", "30000\n", "30000\n", true),
        ("name", other, "16384\n", false),
        ("name", other, "16384\n", true),
    ] {
        let _ = fs::remove_file("name");
        fs::write("volume", "40000\n")?;
        let worker = lower_volume().await?;
        fs::write("refuse", "3\n")?;
        worker.limit(100, false).await;
        wait_for_refusals(0).await?;
        fs::write(file, choice)?;
        // Without a speech start, this report changes nothing during a restore.
        worker.limit(15, speech).await;
        // Two more attempts would be due by now.
        sleep(Duration::from_millis(1200)).await;
        assert_eq!(fs::read_to_string("volume")?, level, "{file} {speech}");
        worker.shutdown().await;
        assert_eq!(fs::read_to_string("volume")?, level, "{file} at shutdown");
    }
    fs::remove_file("name")?;

    // New speech starts while the restore is still due, just as the mixer recovers.
    for obstacle in ["refuse", "gone", "hold-read"] {
        fs::write("volume", "40000\n")?;
        let worker = lower_volume().await?;
        fs::write("written", "")?;
        fs::write(obstacle, "3\n")?;
        worker.limit(100, false).await;
        if obstacle == "refuse" {
            wait_for_refusals(0).await?;
        } else {
            sleep(Duration::from_millis(100)).await;
        }
        worker.limit(15, true).await;
        if obstacle != "refuse" {
            sleep(Duration::from_millis(100)).await;
            fs::remove_file(obstacle)?;
        }
        wait_for("9830")
            .await
            .with_context(|| format!("new speech was ignored after {obstacle}"))?;
        sleep(Duration::from_millis(700)).await;
        assert_eq!(fs::read_to_string("volume")?, "9830\n", "{obstacle}");
        check_written(16384)?;
        worker.limit(100, false).await;
        wait_for("40000")
            .await
            .context("the new speech lost the original level")?;
        worker.shutdown().await;
    }

    // A mixer that never recovers cannot hold up a stopping service.
    let worker = lower_volume().await?;
    fs::write("refuse", "1000\n")?;
    worker.limit(100, false).await;
    wait_for_refusals(997).await?;
    timeout(Duration::from_secs(3), worker.shutdown()).await?;

    // Neither can queued speech while each check of the mixer runs into its timeout.
    let worker = Conversation::new("00:11:22:33:44:55".parse()?);
    fs::write("hold-read", "")?;
    for _ in 0..4 {
        worker.limit(15, true).await;
    }
    sleep(Duration::from_millis(100)).await;
    timeout(Duration::from_secs(3), worker.shutdown())
        .await
        .context("queued speech held up the stop")
}

#[test]
fn speech_start_while_the_output_is_missing_lowers_volume_when_it_returns() -> Result<()> {
    pulse::isolated(missed_speech_start)
}

#[tokio::main(flavor = "current_thread")]
async fn missed_speech_start() -> Result<()> {
    let pair = "00:11:22:33:44:55".parse()?;
    fs::write("volume", "40000\n")?;
    let worker = miss_start(pair).await?;
    fs::remove_file("gone")?;
    wait_for("16384").await?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "40000\n");

    let worker = miss_start(pair).await?;
    worker.limit(100, false).await;
    fs::remove_file("gone")?;
    sleep(Duration::from_millis(700)).await;
    assert_eq!(fs::read_to_string("volume")?, "40000\n");
    worker.shutdown().await;

    // Teardown can start before the worker receives the end of speech.
    let worker = miss_start(pair).await?;
    worker.limit(100, false).await;
    assert!(
        worker.finish().await?.is_none(),
        "carried an ended conversation"
    );

    // A repeated start while only the headset is available keeps waiting for stereo.
    let worker = miss_start(pair).await?;
    fs::write("headset", "30000\n")?;
    fs::remove_file("gone")?;
    worker.limit(25, true).await;
    sleep(Duration::from_millis(700)).await;
    assert_eq!(fs::read_to_string("headset")?, "30000\n");
    fs::remove_file("headset")?;
    wait_for("16384")
        .await
        .context("headset return discarded the missed speech start")?;
    worker.shutdown().await;
    assert_eq!(fs::read_to_string("volume")?, "40000\n");
    Ok(())
}

async fn miss_start(pair: bluer::Address) -> Result<Conversation> {
    if fs::exists("observed-missing")? {
        fs::remove_file("observed-missing")?;
    }
    fs::write("gone", "")?;
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    wait_for_missing_output().await?;
    Ok(worker)
}

#[test]
fn a_manual_volume_change_cancels_a_missed_speech_start() -> Result<()> {
    pulse::isolated(manual_after_missed_start)
}

#[tokio::main(flavor = "current_thread")]
async fn manual_after_missed_start() -> Result<()> {
    let pair = "00:11:22:33:44:55".parse()?;
    fs::write("volume", "32768 16384\n")?;
    let worker = miss_start(pair).await?;
    fs::remove_file("gone")?;
    worker.set_volume(50).await?;
    sleep(Duration::from_millis(700)).await;
    assert_eq!(
        fs::read_to_string("volume")?,
        "32768 16384\n",
        "manual volume change kept the pending fade"
    );
    worker.shutdown().await;

    // Stereo returns above 100%, then the user lowers it in the desktop mixer.
    fs::write("volume", "78643\n")?;
    let worker = miss_start(pair).await?;
    fs::remove_file("gone")?;
    sleep(Duration::from_millis(700)).await;
    fs::write("volume", "58982\n")?;
    sleep(Duration::from_millis(900)).await;
    assert_eq!(fs::read_to_string("volume")?, "58982\n");
    worker.shutdown().await;
    Ok(())
}

#[test]
fn mixer_errors_are_translatable() -> Result<()> {
    pulse::isolated(check_mixer_errors)
}

#[tokio::main(flavor = "current_thread")]
async fn check_mixer_errors() -> Result<()> {
    let pair = "00:11:22:33:44:55".parse()?;
    fs::write("volume", "32768\n")?;
    let sink = Sink::find(pair).await?;
    fs::write("volume", "broken\n")?;
    let malformed = Sink::find(pair).await.unwrap_err();
    fs::remove_file("pactl")?;
    let missing = sink.set("mute", 1).await.unwrap_err();
    assert_eq!(
        [malformed.to_string(), missing.to_string()],
        ["Audio output unavailable"; 2]
    );
    Ok(())
}
