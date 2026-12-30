#[path = "common/mpris.rs"]
mod mpris;
use anyhow::Result;
use plasmapods::audio::{Sink, pause_routed};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::time::{Duration, timeout};

fn route() -> (Sink, serde_json::Value) {
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let sink = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let stream = json!({"index":7,"sink":42,"corked":false,"properties":{"pipewire.access.portal.app_id":"com.example.Music"}});
    (sink, stream)
}

#[tokio::test]
async fn pause_a_player_once_even_when_it_has_two_mpris_names() -> Result<()> {
    let (mut daemon, _player, client, mut rx) = mpris::setup(true).await?;
    let (sink, stream) = route();
    let ticket = pause_routed(&client, &sink, std::slice::from_ref(&stream))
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
    assert!(!ticket.matches(&sink, &[moved]));
    assert!(!ticket.matches(&sink, &[paused.clone(), stream.clone()]));
    assert!(
        pause_routed(&client, &sink, std::slice::from_ref(&stream))
            .await?
            .is_none()
    );
    ticket.resume(&client, &sink, &[paused]).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), rx.recv()).await?,
        Some("Play")
    );
    plasmapods::audio::skip_routed(&client, &sink, &[stream], plasmapods::Press::Double).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), rx.recv()).await?,
        Some("Next")
    );
    daemon.kill().await?;
    Ok(())
}

// Chrome 158 plays from an audio helper and publishes no DesktopEntry.
#[tokio::test]
async fn pause_a_player_whose_helper_process_plays_the_audio() -> Result<()> {
    use std::process::{Command, Stdio};
    if std::env::var_os("PLASMAPODS_AUDIO_HELPER").is_some() {
        std::io::stdin().read_line(&mut String::new())?;
        return Ok(());
    }
    let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
    let (sink, mut stream) = route();
    let mut helper = Command::new(std::env::current_exe()?);
    helper
        .args(["--exact", std::thread::current().name().unwrap()])
        .env("PLASMAPODS_AUDIO_HELPER", "1");
    // A player can also launch another app, such as an external video player.
    for (mut command, expected) in [(Command::new("cat"), None), (helper, Some("Pause"))] {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        stream["properties"] = json!({"application.process.id": child.id().to_string(),
            "application.process.binary": "chrome"});
        let ticket = pause_routed(&client, &sink, std::slice::from_ref(&stream)).await;
        drop(child.stdin.take());
        child.wait()?;
        assert_eq!(ticket?.is_some(), expected.is_some());
        assert_eq!(calls.try_recv().ok(), expected);
    }
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn kde_connect_player_is_never_controlled_even_under_another_alias() -> Result<()> {
    let (mut daemon, player, client, mut calls) = mpris::setup(true).await?;
    player
        .request_name("org.mpris.MediaPlayer2.kdeconnect.Phone")
        .await?;
    let (sink, stream) = route();
    plasmapods::audio::skip_routed(
        &client,
        &sink,
        std::slice::from_ref(&stream),
        plasmapods::Press::Double,
    )
    .await?;
    assert!(
        timeout(Duration::from_millis(100), calls.recv())
            .await
            .is_err()
    );
    assert!(pause_routed(&client, &sink, &[stream]).await?.is_none());
    assert!(calls.try_recv().is_err());
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn mixed_audio_blocks_autopause_but_stem_can_target_one_player() -> Result<()> {
    let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
    let (sink, stream) = route();
    let mut inputs = [
        stream,
        json!({"index":8,"sink":42,"corked":false,"properties":{"application.process.binary":"other"}}),
    ];
    assert!(pause_routed(&client, &sink, &inputs).await?.is_none());
    plasmapods::audio::skip_routed(&client, &sink, &inputs, plasmapods::Press::Double).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), calls.recv()).await?,
        Some("Next")
    );
    inputs[1]["sink"] = serde_json::Value::Null;
    assert!(pause_routed(&client, &sink, &inputs).await?.is_none());
    assert!(
        timeout(Duration::from_millis(100), calls.recv())
            .await
            .is_err()
    );
    daemon.kill().await?;
    Ok(())
}

struct StalledIdentity;
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl StalledIdentity {
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "com.example.Music"
    }

    #[zbus(property)]
    async fn identity(&self) -> String {
        std::future::pending().await
    }
}

#[tokio::test]
async fn a_stalled_identity_does_not_block_a_double_press() -> Result<()> {
    let (mut daemon, player, client, mut calls) = mpris::setup(true).await?;
    let path = "/org/mpris/MediaPlayer2";
    let server = player.object_server();
    server.remove::<mpris::Desktop, _>(path).await?;
    server.at(path, StalledIdentity).await?;
    let (sink, stream) = route();
    plasmapods::audio::skip_routed(&client, &sink, &[stream], plasmapods::Press::Double).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), calls.recv()).await?,
        Some("Next")
    );
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn paused_status_alone_cannot_resume_an_active_non_chromium_stream() -> Result<()> {
    let (mut daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let (sink, stream) = route();
    let ticket = pause_routed(&bus, &sink, std::slice::from_ref(&stream))
        .await?
        .unwrap();
    assert_eq!(calls.try_recv()?, "Pause");
    ticket.resume(&bus, &sink, &[stream]).await?;
    assert!(
        timeout(Duration::from_millis(150), calls.recv())
            .await
            .is_err()
    );
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn successful_pause_call_without_a_paused_player_never_allows_resume() -> Result<()> {
    let (mut daemon, _player, client, mut calls) = mpris::setup(false).await?;
    let (sink, stream) = route();
    let ticket = pause_routed(&client, &sink, &[stream]).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    assert!(ticket.is_none());
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn manual_play_then_pause_invalidates_resume() -> Result<()> {
    manual_pause(false).await?;
    manual_pause(true).await
}

async fn manual_pause(before_confirmation: bool) -> Result<()> {
    let (mut daemon, server, bus, mut calls) = mpris::setup(true).await?;
    let transport = server
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
    transport
        .get()
        .await
        .delay_confirmation
        .store(before_confirmation, Ordering::Relaxed);
    let (sink, mut stream) = route();
    let inputs = [stream.clone()];
    let mut pause = std::pin::pin!(pause_routed(&bus, &sink, &inputs));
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
    ticket.resume(&bus, &sink, &[stream]).await?;
    assert!(
        timeout(Duration::from_millis(150), calls.recv())
            .await
            .is_err()
    );
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn pause_and_resume_a_native_stream_without_process_metadata() -> Result<()> {
    let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
    let (sink, mut stream) = route();
    stream["properties"] = json!({
        "application.icon_name": "com.example.Music",
        "application.name": "Music",
        "node.name": "Music"
    });
    let ticket = pause_routed(&client, &sink, std::slice::from_ref(&stream))
        .await?
        .expect("unique native stream");
    assert_eq!(calls.try_recv()?, "Pause");
    stream["corked"] = true.into();
    ticket.resume(&client, &sink, &[stream]).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), calls.recv()).await?,
        Some("Play")
    );
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn pause_invalidation_is_confirmed_by_a_fresh_read() -> Result<()> {
    let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let transport = player
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
    transport.get_mut().await.invalidate_on_pause = true;
    let (sink, mut stream) = route();
    let ticket = pause_routed(&bus, &sink, std::slice::from_ref(&stream))
        .await?
        .unwrap();
    assert_eq!(calls.try_recv()?, "Pause");
    stream["corked"] = true.into();
    ticket.resume(&bus, &sink, &[stream]).await?;
    assert_eq!(
        timeout(Duration::from_secs(1), calls.recv()).await?,
        Some("Play")
    );
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn invalidation_after_confirmation_cancels_resume_even_without_a_pause_signal() -> Result<()>
{
    invalidate_after_confirmation("PlaybackStatus", None).await?;
    invalidate_after_confirmation("Metadata", None).await?;
    invalidate_after_confirmation("Metadata", Some("/track/1")).await
}

async fn invalidate_after_confirmation(property: &str, track: Option<&'static str>) -> Result<()> {
    let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let transport = player
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
    transport.get_mut().await.track = track;
    transport
        .get()
        .await
        .delay_confirmation
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let (sink, mut stream) = route();
    let ticket = pause_routed(&bus, &sink, std::slice::from_ref(&stream))
        .await?
        .unwrap();
    assert_eq!(calls.try_recv()?, "Pause");
    zbus::fdo::Properties::properties_changed(
        transport.signal_emitter(),
        "org.mpris.MediaPlayer2.Player".try_into()?,
        Default::default(),
        vec![property].into(),
    )
    .await?;
    stream["corked"] = true.into();
    ticket.resume(&bus, &sink, &[stream]).await?;
    assert!(
        timeout(Duration::from_millis(150), calls.recv())
            .await
            .is_err()
    );
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn manual_pause_during_initial_status_read_is_not_ours() -> Result<()> {
    let (mut daemon, server, bus, mut calls) = mpris::setup(true).await?;
    let transport = server
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
    // The initial snapshot still reports Playing just as the user pauses.
    {
        let mut player = transport.get_mut().await;
        player.playing = false;
        player
            .delay_confirmation
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let (sink, stream) = route();
    assert!(pause_routed(&bus, &sink, &[stream]).await?.is_none());
    assert!(calls.try_recv().is_err());
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn changed_track_while_paused_blocks_resume() -> Result<()> {
    let original = Some("/track/1");
    let other = Some("/track/2");
    for (updates, notify, resume) in [
        (vec![other], true, false),
        (vec![other], false, false),
        (vec![other, original], true, false),
        (vec![None], true, false),
        (vec![original], true, true),
    ] {
        let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
        let transport = player
            .object_server()
            .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
            .await?;
        transport.get_mut().await.track = original;
        let (sink, mut stream) = route();
        let ticket = pause_routed(&bus, &sink, std::slice::from_ref(&stream))
            .await?
            .unwrap();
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
        ticket.resume(&bus, &sink, &[stream]).await?;
        if resume {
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
}

#[tokio::test]
async fn metadata_error_allows_pause_but_not_resume() -> Result<()> {
    let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let transport = player
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
    transport.get_mut().await.metadata_error = true;
    let (sink, stream) = route();
    let ticket = pause_routed(&bus, &sink, &[stream]).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    assert!(ticket.is_none(), "unable to verify track identity");
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn withdrawn_player_cannot_resume_after_its_status_reply() -> Result<()> {
    static READ: tokio::sync::Notify = tokio::sync::Notify::const_new();
    let (mut daemon, player, bus, mut calls) =
        mpris::setup_with_status(true, || READ.notify_waiters()).await?;
    let (sink, mut stream) = route();
    let ticket = pause_routed(&bus, &sink, std::slice::from_ref(&stream))
        .await?
        .unwrap();
    assert_eq!(calls.try_recv()?, "Pause");
    stream["corked"] = true.into();
    let streams = [stream];
    let mut resume = std::pin::pin!(ticket.resume(&bus, &sink, &streams));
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
}

struct Slow(Arc<AtomicBool>);
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Slow {
    #[zbus(property)]
    async fn desktop_entry(&self) -> &str {
        self.0.store(true, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(600)).await;
        "com.example.Music"
    }
}

async fn slow_instance(client: &zbus::Connection) -> Result<Arc<AtomicBool>> {
    let queried = Arc::new(AtomicBool::new(false));
    client
        .object_server()
        .at("/org/mpris/MediaPlayer2", Slow(queried.clone()))
        .await?;
    client
        .request_name("org.mpris.MediaPlayer2.Example.instance2")
        .await?;
    Ok(queried)
}

#[tokio::test]
async fn stem_press_without_active_inputs_skips_player_discovery() -> Result<()> {
    let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
    let queried = slow_instance(&client).await?;
    let (sink, stream) = route();
    for inputs in [
        vec![],
        vec![
            json!({"sink":42,"corked":true}),
            json!({"sink":19,"corked":false}),
        ],
        vec![stream, json!({"sink":42})],
    ] {
        plasmapods::audio::skip_routed(&client, &sink, &inputs, plasmapods::Press::Double).await?;
        assert!(
            !queried.load(Ordering::Relaxed),
            "queried a player for {inputs:?}"
        );
        assert!(calls.try_recv().is_err());
    }
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn remote_inputs_skip_player_discovery_for_stem_presses_and_auto_pause() -> Result<()> {
    use plasmapods::{Press, audio::skip_routed};

    let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
    let (sink, local) = route();
    let inputs = [
        json!({"index":8,"sink":42,"corked":false,"properties":{
            "application.id":"org.kde.kdeconnect","application.process.id":std::process::id().to_string()
        }}),
        json!({"index":9,"sink":42,"corked":false,"properties":{"application.process.binary":"playerctld"}}),
        local,
    ];
    skip_routed(&client, &sink, &inputs, Press::Double).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), calls.recv()).await?,
        Some("Next")
    );

    client.clone().close().await?;
    skip_routed(&client, &sink, &inputs[..2], Press::Double).await?;
    assert!(
        skip_routed(&client, &sink, &inputs, Press::Double)
            .await
            .is_err()
    );

    let [remote, _, local] = inputs;
    let inputs = [remote, local];
    assert!(pause_routed(&client, &sink, &inputs[..1]).await?.is_none());
    assert!(pause_routed(&client, &sink, &inputs).await?.is_none());
    assert!(pause_routed(&client, &sink, &inputs[1..]).await.is_err());
    daemon.kill().await?;
    Ok(())
}

#[tokio::test]
async fn a_slow_second_instance_does_not_make_a_portal_stream_unique() -> Result<()> {
    let (mut daemon, _player, client, mut calls) = mpris::setup(true).await?;
    let queried = slow_instance(&client).await?;
    let (sink, stream) = route();
    let pause = pause_routed(&client, &sink, std::slice::from_ref(&stream));
    let ticket = timeout(Duration::from_secs(2), pause).await??;
    assert!(queried.load(Ordering::Relaxed));
    assert!(ticket.is_none(), "multiple instances could own this stream");
    assert!(calls.try_recv().is_err());
    daemon.kill().await?;
    Ok(())
}
