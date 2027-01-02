use super::{Paused, Playback, ResumeTrigger, pause_on};
use crate::audio::{mpris, pulse};
#[path = "mpris_checks.rs"]
mod mpris_checks;
#[path = "slow_players.rs"]
mod slow_players;
use anyhow::Result;
use serde_json::{Value, json};
use slow_players::{StalledIdentity, slow_instance};
use std::fs;
use std::sync::atomic::Ordering;
use tokio::time::{Duration, timeout};
use zbus::Connection;

const PAIR: bluer::Address = bluer::Address([0, 0x11, 0x22, 0x33, 0x44, 0x55]);

fn isolated(case: impl Future<Output = Result<()>>) -> Result<()> {
    pulse::isolated(|| {
        fs::write("volume", "32768\n")?;
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(case)
    })
}

fn stream() -> Value {
    json!({"index":7,"sink":42,"corked":false,"properties":{"pipewire.access.portal.app_id":"com.example.Music"}})
}

fn route(inputs: &[Value]) -> Result<()> {
    fs::write("streams", format!("{}\n", serde_json::to_string(inputs)?))?;
    Ok(())
}

async fn pause(bus: &Connection, inputs: &[Value]) -> Result<Option<Paused>> {
    route(inputs)?;
    pause_on(bus, PAIR, &mut None).await
}

async fn next(bus: &Connection, inputs: &[Value]) -> Result<()> {
    route(inputs)?;
    Playback::default()
        .skip(bus, PAIR, crate::Press::Double)
        .await
}

async fn resume(ticket: &Paused, bus: &Connection, inputs: &[Value]) -> Result<bool> {
    route(inputs)?;
    ticket
        .resume_on(bus, PAIR, ResumeTrigger::Reinsertion)
        .await
}

#[test]
fn pause_a_player_once_even_when_it_has_two_mpris_names() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, client, mut rx) = mpris::setup(true).await?;
        let stream = stream();
        let ticket = pause(&client, std::slice::from_ref(&stream))
            .await?
            .unwrap();
        assert_eq!(
            timeout(Duration::from_secs(2), rx.recv()).await?,
            Some("Pause")
        );
        assert!(
            timeout(Duration::from_millis(200), rx.recv())
                .await
                .is_err(),
            "Duplicate Pause call"
        );
        let mut paused = stream.clone();
        paused["corked"] = true.into();
        let mut moved = paused.clone();
        moved["sink"] = 19.into();
        assert!(!resume(&ticket, &client, &[moved]).await?);
        assert!(!resume(&ticket, &client, &[paused.clone(), stream.clone()]).await?);
        assert!(
            pause(&client, std::slice::from_ref(&stream))
                .await?
                .is_none()
        );
        assert!(resume(&ticket, &client, &[paused]).await?);
        assert_eq!(
            timeout(Duration::from_secs(2), rx.recv()).await?,
            Some("Play")
        );
        next(&client, &[stream]).await?;
        assert_eq!(
            timeout(Duration::from_secs(2), rx.recv()).await?,
            Some("Next")
        );
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn pause_a_player_whose_helper_process_plays_the_audio() -> Result<()> {
    if std::env::args_os()
        .next()
        .is_some_and(|arg| arg == "audio-helper")
    {
        std::io::stdin().read_line(&mut String::new())?;
        return Ok(());
    }
    isolated(async {
        // Chrome 158 plays from an audio helper and publishes no DesktopEntry.
        for entry in [None, Some(""), Some("com.example.Music")] {
            pause_helper(entry).await?;
        }
        Ok(())
    })
}

async fn pause_helper(entry: Option<&'static str>) -> Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let (mut daemon, player, client, mut calls) = mpris::setup(true).await?;
    let server = player.object_server();
    let path = "/org/mpris/MediaPlayer2";
    if let Some(entry) = entry {
        let desktop = server.interface::<_, mpris::Desktop>(path).await?;
        desktop.get_mut().await.entry = entry;
    } else {
        server.remove::<mpris::Desktop, _>(path).await?;
    }
    let mut stream = stream();
    let mut helper = Command::new(std::env::current_exe()?);
    helper
        .arg0("audio-helper")
        .args(["--exact", std::thread::current().name().unwrap()]);
    // A player can also launch another app, such as an external video player.
    for (mut command, expected) in [(Command::new("/bin/cat"), None), (helper, Some("Pause"))] {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        stream["properties"] = json!({"application.process.id": child.id().to_string(),
            "application.process.binary": "chrome"});
        let ticket = pause(&client, std::slice::from_ref(&stream)).await;
        drop(child.stdin.take());
        assert!(child.wait()?.success());
        assert_eq!(
            ticket?.is_some(),
            expected.is_some(),
            "DesktopEntry {entry:?}"
        );
        assert_eq!(calls.try_recv().ok(), expected, "DesktopEntry {entry:?}");
    }
    daemon.kill().await?;
    Ok(())
}

#[test]
fn kde_connect_player_is_never_controlled_even_under_another_alias() -> Result<()> {
    isolated(async {
        let (mut daemon, player, client, mut calls) = mpris::setup(true).await?;
        player
            .request_name("org.mpris.MediaPlayer2.kdeconnect.Phone")
            .await?;
        let stream = stream();
        next(&client, std::slice::from_ref(&stream)).await?;
        assert!(
            timeout(Duration::from_millis(100), calls.recv())
                .await
                .is_err()
        );
        assert!(pause(&client, &[stream]).await?.is_none());
        assert!(calls.try_recv().is_err());
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn mixed_audio_blocks_autopause_but_stem_can_target_one_player() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
        let stream = stream();
        let mut inputs = [
            stream,
            json!({"index":8,"sink":42,"corked":false,"properties":{"application.process.binary":"other"}}),
        ];
        assert!(pause(&client, &inputs).await?.is_none());
        next(&client, &inputs).await?;
        assert_eq!(
            timeout(Duration::from_secs(2), calls.recv()).await?,
            Some("Next")
        );
        inputs[1]["sink"] = serde_json::Value::Null;
        assert!(pause(&client, &inputs).await?.is_none());
        assert!(
            timeout(Duration::from_millis(100), calls.recv())
                .await
                .is_err()
        );
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn a_stalled_identity_does_not_block_a_double_press() -> Result<()> {
    isolated(async {
        let (mut daemon, player, client, mut calls) = mpris::setup(true).await?;
        let path = "/org/mpris/MediaPlayer2";
        let server = player.object_server();
        server.remove::<mpris::Desktop, _>(path).await?;
        server.at(path, StalledIdentity).await?;
        let stream = stream();
        next(&client, &[stream]).await?;
        assert_eq!(
            timeout(Duration::from_secs(2), calls.recv()).await?,
            Some("Next")
        );
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn paused_status_alone_cannot_resume_an_active_non_chromium_stream() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, bus, mut calls) = mpris::setup(true).await?;
        let stream = stream();
        let ticket = pause(&bus, std::slice::from_ref(&stream)).await?.unwrap();
        assert_eq!(calls.try_recv()?, "Pause");
        resume(&ticket, &bus, &[stream]).await?;
        mpris_checks::assert_no_call(&mut calls, "uncorked stream").await;
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn successful_pause_call_without_a_paused_player_never_allows_resume() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, client, mut calls) = mpris::setup(false).await?;
        let stream = stream();
        let ticket = pause(&client, &[stream]).await?;
        assert_eq!(calls.try_recv()?, "Pause");
        assert!(ticket.is_none());
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn manual_play_then_pause_invalidates_resume() -> Result<()> {
    isolated(async {
        manual_pause(false).await?;
        manual_pause(true).await
    })
}

async fn manual_pause(before_confirmation: bool) -> Result<()> {
    let (mut daemon, server, bus, mut calls) = mpris::setup(true).await?;
    let transport = mpris_checks::transport(&server).await?;
    transport
        .get()
        .await
        .delay_confirmation
        .store(before_confirmation, Ordering::Relaxed);
    let mut stream = stream();
    let inputs = [stream.clone()];
    let mut pause = std::pin::pin!(pause(&bus, &inputs));
    let ticket = if before_confirmation {
        // Stop driving confirmation after the first stale read, until both manual commands finish.
        tokio::select! {
            _ = &mut pause => panic!("confirmed before manual commands"),
            _ = async {
                while transport.get().await.delay_confirmation.load(Ordering::Relaxed) {
                    tokio::task::yield_now().await;
                }
            } => None,
        }
    } else {
        Some(pause.as_mut().await?.unwrap())
    };
    assert_eq!(calls.try_recv()?, "Pause");
    let player = zbus::Proxy::new(
        &bus,
        "org.mpris.MediaPlayer2.Example",
        "/org/mpris/MediaPlayer2",
        "org.mpris.MediaPlayer2.Player",
    )
    .await?;
    for method in ["Play", "Pause"] {
        player.call::<_, _, ()>(method, &()).await?;
        assert_eq!(calls.try_recv()?, method);
    }
    let ticket = match ticket {
        Some(ticket) => ticket,
        None => pause.await?.unwrap(),
    };
    stream["corked"] = true.into();
    resume(&ticket, &bus, &[stream]).await?;
    mpris_checks::assert_no_call(&mut calls, "manual pause").await;
    daemon.kill().await?;
    Ok(())
}

#[test]
fn pause_and_resume_a_native_stream_without_process_metadata() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
        let mut stream = stream();
        stream["properties"] = json!({
            "application.icon_name": "com.example.Music",
            "application.name": "Music",
            "node.name": "Music"
        });
        let ticket = pause(&client, std::slice::from_ref(&stream))
            .await?
            .expect("unique native stream");
        assert_eq!(calls.try_recv()?, "Pause");
        stream["corked"] = true.into();
        resume(&ticket, &client, &[stream]).await?;
        assert_eq!(
            timeout(Duration::from_secs(2), calls.recv()).await?,
            Some("Play")
        );
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn pause_invalidation_is_confirmed_by_a_fresh_read() -> Result<()> {
    isolated(async {
        let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
        let transport = mpris_checks::transport(&player).await?;
        transport.get_mut().await.invalidate_on_pause = true;
        let mut stream = stream();
        let ticket = pause(&bus, std::slice::from_ref(&stream)).await?.unwrap();
        assert_eq!(calls.try_recv()?, "Pause");
        stream["corked"] = true.into();
        resume(&ticket, &bus, &[stream]).await?;
        assert_eq!(
            timeout(Duration::from_secs(1), calls.recv()).await?,
            Some("Play")
        );
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn invalidation_after_confirmation_cancels_resume_even_without_a_pause_signal() -> Result<()> {
    isolated(async {
        invalidate_after_confirmation("PlaybackStatus", None).await?;
        invalidate_after_confirmation("Metadata", None).await?;
        invalidate_after_confirmation("Metadata", Some("/track/1")).await
    })
}

async fn invalidate_after_confirmation(property: &str, track: Option<&'static str>) -> Result<()> {
    let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let transport = mpris_checks::transport(&player).await?;
    transport.get_mut().await.track = track;
    transport
        .get()
        .await
        .delay_confirmation
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let mut stream = stream();
    let ticket = pause(&bus, std::slice::from_ref(&stream)).await?.unwrap();
    assert_eq!(calls.try_recv()?, "Pause");
    zbus::fdo::Properties::properties_changed(
        transport.signal_emitter(),
        "org.mpris.MediaPlayer2.Player".try_into()?,
        Default::default(),
        vec![property].into(),
    )
    .await?;
    stream["corked"] = true.into();
    resume(&ticket, &bus, &[stream]).await?;
    mpris_checks::assert_no_call(&mut calls, "invalidated property").await;
    daemon.kill().await?;
    Ok(())
}

#[test]
fn manual_pause_during_initial_status_read_is_not_ours() -> Result<()> {
    isolated(async {
        let (mut daemon, server, bus, mut calls) = mpris::setup(true).await?;
        let transport = mpris_checks::transport(&server).await?;
        // The initial snapshot still reports Playing just as the user pauses.
        {
            let mut player = transport.get_mut().await;
            player.playing = false;
            player
                .delay_confirmation
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let stream = stream();
        assert!(pause(&bus, &[stream]).await?.is_none());
        assert!(calls.try_recv().is_err());
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn changed_track_while_paused_blocks_resume() -> Result<()> {
    isolated(async {
        let original = Some("/track/1");
        let other = Some("/track/2");
        for (updates, notify, should_resume) in [
            (vec![other], true, false),
            (vec![other], false, false),
            (vec![other, original], true, false),
            (vec![None], true, false),
            (vec![original], true, true),
        ] {
            let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
            let transport = mpris_checks::transport(&player).await?;
            transport.get_mut().await.track = original;
            let mut stream = stream();
            let ticket = pause(&bus, std::slice::from_ref(&stream)).await?.unwrap();
            assert_eq!(calls.try_recv()?, "Pause");
            stream["corked"] = true.into();
            // MPRIS Next can change the track without changing PlaybackStatus.
            for &track in &updates {
                let mut player = transport.get_mut().await;
                player.track = track;
                if notify {
                    player.metadata_changed(transport.signal_emitter()).await?;
                }
            }
            resume(&ticket, &bus, &[stream]).await?;
            if should_resume {
                assert_eq!(
                    timeout(Duration::from_secs(1), calls.recv()).await?,
                    Some("Play")
                );
            } else {
                let command = timeout(Duration::from_millis(150), calls.recv()).await;
                assert!(
                    command.is_err(),
                    "{updates:?}, notify={notify}: {command:?}"
                );
            }
            daemon.kill().await?;
        }
        Ok(())
    })
}

#[test]
fn metadata_error_allows_pause_but_not_resume() -> Result<()> {
    isolated(async {
        let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
        let transport = mpris_checks::transport(&player).await?;
        transport.get_mut().await.metadata_error = true;
        let stream = stream();
        let ticket = pause(&bus, &[stream]).await?;
        assert_eq!(calls.try_recv()?, "Pause");
        assert!(ticket.is_none(), "unable to verify track identity");
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn withdrawn_player_cannot_resume_after_its_status_reply() -> Result<()> {
    isolated(async {
        static READ: tokio::sync::Notify = tokio::sync::Notify::const_new();
        let (mut daemon, player, bus, mut calls) =
            mpris::setup_with_status(true, || READ.notify_waiters()).await?;
        let mut stream = stream();
        let ticket = pause(&bus, std::slice::from_ref(&stream)).await?.unwrap();
        assert_eq!(calls.try_recv()?, "Pause");
        stream["corked"] = true.into();
        let streams = [stream];
        let mut resume = std::pin::pin!(resume(&ticket, &bus, &streams));
        // Stop advertising the player while its status reply is in flight.
        tokio::select! {
            biased;
            _ = READ.notified() => {}
            _ = &mut resume => panic!("missing status check"),
        }
        player
            .release_name("org.mpris.MediaPlayer2.Example")
            .await?;
        player
            .release_name("org.mpris.MediaPlayer2.Example.instance1")
            .await?;
        resume.await?;
        let command = timeout(Duration::from_millis(150), calls.recv()).await;
        assert!(
            command.is_err(),
            "controlled a withdrawn player: {command:?}"
        );
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn stem_press_without_active_inputs_skips_player_discovery() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
        let queried = slow_instance(&client).await?;
        let stream = stream();
        for inputs in [
            vec![],
            vec![
                json!({"sink":42,"corked":true}),
                json!({"sink":19,"corked":false}),
            ],
            vec![stream, json!({"sink":42})],
        ] {
            next(&client, &inputs).await?;
            assert!(
                !queried.load(Ordering::Relaxed),
                "queried a player for {inputs:?}"
            );
            assert!(calls.try_recv().is_err());
        }
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn remote_inputs_skip_player_discovery_for_stem_presses_and_auto_pause() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
        let local = stream();
        let inputs = [
            json!({"index":8,"sink":42,"corked":false,"properties":{
                "application.id":"org.kde.kdeconnect","application.process.id":std::process::id().to_string()
            }}),
            json!({"index":9,"sink":42,"corked":false,"properties":{"application.process.binary":"playerctld"}}),
            local,
        ];
        next(&client, &inputs).await?;
        assert_eq!(
            timeout(Duration::from_secs(2), calls.recv()).await?,
            Some("Next")
        );

        client.clone().close().await?;
        next(&client, &inputs[..2]).await?;
        assert!(next(&client, &inputs).await.is_err());

        let [remote, _, local] = inputs;
        let inputs = [remote, local];
        assert!(pause(&client, &inputs[..1]).await?.is_none());
        assert!(pause(&client, &inputs).await?.is_none());
        assert!(pause(&client, &inputs[1..]).await.is_err());
        daemon.kill().await?;
        Ok(())
    })
}

#[test]
fn a_slow_second_instance_does_not_make_a_portal_stream_unique() -> Result<()> {
    isolated(async {
        let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
        let queried = slow_instance(&client).await?;
        let stream = stream();
        let pause = pause(&client, std::slice::from_ref(&stream));
        let ticket = timeout(Duration::from_secs(2), pause).await??;
        assert!(queried.load(Ordering::Relaxed));
        assert!(ticket.is_none(), "multiple instances could own this stream");
        assert!(calls.try_recv().is_err());
        daemon.kill().await?;
        Ok(())
    })
}
