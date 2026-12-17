use anyhow::{Context, Result};
use plasmapods::audio::{Conversation, ConversationPolicy, Sink};
use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};
use tokio::time::{Duration, sleep, timeout};

// Run the async worker with only a fake pactl on its PATH.
#[test]
fn conversation_uses_only_the_matching_sink() -> Result<()> {
    if env::var_os("PLASMAPODS_FAKE_PULSE").is_some() {
        assert_eq!(env::var_os("PATH").unwrap(), env::current_dir()?);
        return exercise();
    }
    let dir = env::temp_dir().join(format!("plasmapods-audio-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let fake = dir.join("pactl");
    fs::write(
        &fake,
        r#"#!/bin/sh
set -eu
case "$1" in
--format=json)
    if test "$3" = sink-inputs; then
        read -r streams <streams
        printf '%s\n' "$streams"
        exit 0
    fi
    read -r level <volume
    printf '[{"index":42,"name":"bluez_output.00_11_22_33_44_55.1","properties":{"bluetooth.protocol":"a2dp_sink"},"volume":{"left":{"value":%s},"right":{"value":%s}},"mute":false}]' "$level" "$level";;
get-default-sink)
    read -r name <default
    printf '%s\n' "$name";;
set-default-sink)
    test "$2" = bluez_output.00_11_22_33_44_55.1 || exit 1
    printf '%s\n' "$2" >default;;
set-sink-volume)
    test "$2" = 42 || exit 1
    if test -f quantize; then
        printf '%s\n' "$(( (($3 * 127 + 32768) / 65536 * 65536 + 63) / 127 ))" >volume
    else
        printf '%s\n' "$3" >volume
    fi;;
*) exit 1;;
esac
"#,
    )?;
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700))?;
    let status = Command::new(env::current_exe()?)
        .current_dir(&dir)
        .env("PLASMAPODS_FAKE_PULSE", "1")
        .env("PATH", &dir)
        .status()?;
    fs::remove_dir_all(&dir)?;
    assert!(status.success());
    Ok(())
}

async fn wait_for(level: &str) -> Result<()> {
    timeout(Duration::from_secs(3), async {
        while fs::read_to_string("volume").unwrap_or_default().trim() != level {
            sleep(Duration::from_millis(15)).await;
        }
    })
    .await?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn exercise() -> Result<()> {
    fs::write("volume", "40000\n")?;
    let pair = "00:11:22:33:44:55".parse()?;
    fs::write("default", "alsa_output.builtin\n")?;
    let sink = Sink::monitored(pair).await?;
    assert!(!sink.default_output);
    assert!(sink.set("output", 0).await.is_err());
    assert!(Sink::find("00:11:22:33:44:56".parse()?).await.is_err());
    assert_eq!(fs::read_to_string("default")?, "alsa_output.builtin\n");
    sink.set("output", 1).await?;
    assert!(Sink::monitored(pair).await?.default_output);
    check_manual_pause_during_route_check(pair).await?;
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
    let transport = player
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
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

async fn check_no_speech_resume(worker: &Conversation, resume: bool, reports: &[u8]) -> Result<()> {
    let policy = ConversationPolicy {
        mode: 2,
        volume: 0,
        resume,
    };
    let (mut daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut playback = plasmapods::audio::Playback::default();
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
    assert!(
        timeout(Duration::from_millis(150), calls.recv())
            .await
            .is_err()
    );
    daemon.kill().await?;
    Ok(())
}

async fn check_speech_pause(worker: &Conversation) -> Result<()> {
    use plasmapods::audio::{Playback, Speech};
    use serde_json::json;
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
    let route = |paused| {
        let input = json!([{"index":7,"sink":42,"corked":paused,"properties":{"pipewire.access.portal.app_id":"com.example.Music"}}]);
        fs::write("streams", format!("{input}\n"))
    };
    // A transient stream lookup failure must not consume the next speech start.
    fs::write("streams", "invalid\n")?;
    assert!(playback.conversation(&bus, worker, start).await.is_err());
    route(false)?;
    playback.conversation(&bus, worker, update).await?;
    assert!(calls.try_recv().is_err());
    playback.conversation(&bus, worker, start).await?;
    assert_eq!(calls.try_recv().ok(), Some("Pause"), "missed speech pause");
    route(true)?;
    playback.conversation(&bus, worker, start).await?;
    playback.conversation(&bus, worker, end).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), calls.recv()).await?,
        Some("Play")
    );
    route(false)?;
    playback.conversation(&bus, worker, start).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    route(true)?;
    playback.cancel_conversation();
    playback.conversation(&bus, worker, end).await?;
    assert!(
        timeout(Duration::from_millis(150), calls.recv())
            .await
            .is_err()
    );
    assert_eq!(fs::read_to_string("volume")?, "40000\n");
    daemon.kill().await?;
    Ok(())
}

async fn check_manual_pause_during_route_check(pair: bluer::Address) -> Result<()> {
    use plasmapods::audio::{Playback, Wear};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static READS: AtomicUsize = AtomicUsize::new(0);
    static PLAYING: tokio::sync::Notify = tokio::sync::Notify::const_new();
    let (mut daemon, _player, bus, mut calls) = mpris::setup_with_status(true, || {
        if READS.fetch_add(1, Ordering::Relaxed) == 1 {
            PLAYING.notify_one();
        }
    })
    .await?;
    let mut playback = Playback::default();
    fs::write("streams", format!("{}\n", native_streams()))?;
    let removal = Wear::Removed {
        before: 2,
        resume: true,
    };
    // The second Playing reply is in flight. The player pauses manually before
    // the output check finishes, while the mixer still shows an active stream.
    let mut wear = std::pin::pin!(playback.wear(&bus, pair, removal));
    tokio::select! {
        biased;
        _ = PLAYING.notified() => {}
        _ = &mut wear => panic!("missing status check"),
    }
    bus.call_method(
        Some("org.mpris.MediaPlayer2.Example"),
        "/org/mpris/MediaPlayer2",
        Some("org.mpris.MediaPlayer2.Player"),
        "Pause",
        &(),
    )
    .await?;
    assert_eq!(calls.try_recv()?, "Pause");
    wear.await?;
    assert_eq!(
        calls.try_recv().ok(),
        None,
        "sent Pause after a manual pause"
    );
    daemon.kill().await?;
    Ok(())
}

fn move_stream_on_status() {
    if std::path::Path::new("moved").exists() {
        fs::rename("moved", "streams").unwrap();
    }
}

async fn check_moved_player(pair: bluer::Address) -> Result<()> {
    use plasmapods::Press;
    use plasmapods::audio::{Playback, Wear};

    let (mut daemon, _player, bus, mut calls) =
        mpris::setup_with_status(true, move_stream_on_status).await?;
    let mut playback = Playback::default();
    let mut speakers = native_streams();
    speakers[0]["sink"] = 19.into();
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
            playback
                .wear(
                    &bus,
                    pair,
                    Wear::Removed {
                        before: 2,
                        resume: true,
                    },
                )
                .await?;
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
    use plasmapods::audio::{Playback, Wear};
    use serde_json::json;

    let (mut daemon, _player, bus, mut calls) =
        mpris::setup_with_status(true, move_stream_on_status).await?;
    let route = |sink, corked| {
        let input = json!([{"index":7,"sink":sink,"corked":corked,"properties":{"pipewire.access.portal.app_id":"com.example.Music"}}]);
        format!("{input}\n")
    };
    fs::write("streams", route(42, false))?;
    let mut playback = Playback::default();
    playback
        .wear(
            &bus,
            pair,
            Wear::Removed {
                before: 2,
                resume: true,
            },
        )
        .await?;
    assert_eq!(calls.try_recv()?, "Pause");
    fs::write("streams", route(42, true))?;
    fs::write("moved", route(19, true))?;
    playback.wear(&bus, pair, Wear::Reinserted(2)).await?;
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
    use plasmapods::audio::{Playback, Wear};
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
    let remove = || Wear::Removed {
        before: 2,
        resume: true,
    };
    fs::write("streams", format!("[{video}]\n"))?;
    playback.wear(&bus, pair, remove()).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    // Chromium reports Paused while the mixer still feeds silence to the same input.
    playback.wear(&bus, pair, Wear::Reinserted(2)).await?;
    assert_eq!(
        timeout(Duration::from_secs(1), calls.recv())
            .await
            .expect("missing Play after reinsertion"),
        Some("Play")
    );
    playback.wear(&bus, pair, remove()).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    let other = json!({"index":8,"sink":19,"corked":false});
    fs::write("streams", format!("[{video},{other}]\n"))?;
    playback.wear(&bus, pair, Wear::Reinserted(2)).await?;
    assert!(
        timeout(Duration::from_millis(150), calls.recv())
            .await
            .is_err()
    );
    daemon.kill().await?;
    Ok(())
}

async fn check_reinsertion(pair: bluer::Address, worn: &[u8]) -> Result<()> {
    use plasmapods::audio::{Playback, Wear};
    let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let transport = player
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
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
