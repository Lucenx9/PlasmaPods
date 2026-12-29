use super::*;

#[tokio::test]
async fn applying_a_profile_supersedes_deferred_listening_settings() -> Result<()> {
    profile_before_retry(false).await
}

#[tokio::test]
async fn app_rule_supersedes_deferred_listening_settings() -> Result<()> {
    profile_before_retry(true).await
}

async fn profile_before_retry(automatic: bool) -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    for key in ["level", "personal", "conversation", "press"] {
        app.prefs.remember_control(pair.preference_key(), key, 0);
    }
    app.apply_preferences();
    let session = &mut app.state.session;
    let frame = |id, value| [4, 0, 4, 0, 9, 0, id, value, 0, 0, 0];
    for (id, value) in [(0x0d, 4), (0x2e, 80), (0x26, 1), (0x28, 1)] {
        session.report(&frame(id, value)).unwrap();
    }
    app.state.profiles.save(1, session)?;
    session.report(&frame(0x2e, 49)).unwrap();
    session.device.settings.remove("conversation");
    session.report(&frame(0x17, 2)).unwrap();

    // Startup writes failed. The next frame will retry them.
    let mut startup = Startup::default();
    let saved = app.state.saved_controls.clone();
    let restore = app.pair_restore();
    (restore.waiting, restore.replayed) = (saved, true);
    if automatic {
        app.state.profiles.bind("1:music")?;
        assert!(app.rules_enabled(&startup));
        app.on_application(Some("music".into()), None, Some(&mut startup))
            .await;
    } else {
        let (mut apply, reply) = request("profileApply", 1);
        apply.target = Some(pair.id.clone());
        app.request(apply, None, &mut startup).await?;
        reply.await??;
    }
    assert_eq!(app.state.session.device.settings["level"], 80);

    app.retry_waiting(&mut startup, None).await;
    for (key, expected) in [
        ("level", 80),
        ("personal", 1),
        ("conversation", 0),
        ("press", 0),
    ] {
        assert_eq!(app.state.session.device.settings[key], expected, "{key}");
    }
    assert_eq!(app.state.saved_controls["level"], 0);
    app.reset("ready");
    app.state.session.device.model = Some(model);
    app.replay_saved(None, &mut Startup::default()).await;
    let readings = &app.state.session.device.settings;
    for key in ["level", "personal"] {
        assert!(!readings.contains_key(key), "{key}");
    }
    Ok(())
}

#[tokio::test]
async fn deferred_optimization_does_not_repeat_other_controls_on_retry() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3063").unwrap();
    let pair = ready_pair(&mut app, model);
    app.prefs
        .remember_control(pair.preference_key(), "conversation", 1);
    app.prefs
        .remember_control(pair.preference_key(), "optimized", 0);
    app.prefs.remember_control(pair.preference_key(), "stem", 1);
    app.apply_preferences();

    let mut startup = Startup::default();
    app.replay_saved(None, &mut startup).await;
    assert_eq!(app.pair_restore().waiting.get("optimized"), Some(&0));
    assert_eq!(app.state.session.device.settings["conversation"], 1);
    let press = [4, 0, 4, 0, 0x19, 0, 6, 1];
    assert!(app.state.session.device.press(&press).is_some());
    app.control("conversation", 0, None).await?;

    // Retry AACP before receiving the first charge limit Reading.
    app.reset("ready");
    app.state.session.device.model = Some(model);
    let mut retry = Startup::default();
    app.replay_saved(None, &mut retry).await;
    assert_eq!(app.pair_restore().waiting.get("optimized"), Some(&0));
    assert!(app.state.session.device.press(&press).is_some());
    assert_eq!(app.state.session.device.settings.get("conversation"), None);

    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x3b, 1, 0, 0, 0])
        .unwrap();
    app.retry_waiting(&mut retry, None).await;
    assert_eq!(app.state.session.device.settings["optimized"], 0);
    Ok(())
}

#[tokio::test]
async fn canceled_deferred_cycle_stays_canceled_until_bluetooth_reconnect() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.prefs
        .remember_control(pair.preference_key(), "cycle", 7);
    app.apply_preferences();
    let mut startup = Startup::default();
    app.replay_saved(None, &mut startup).await;
    assert_eq!(app.pair_restore().waiting.get("cycle"), Some(&7));
    let (mut req, reply) = request("remember.allowOff", 1);
    req.target = Some(pair.id.clone());
    app.request(req, None, &mut startup).await?;
    reply.await??;
    assert!(app.pair_restore().waiting.is_empty());

    for reconnected in [false, true] {
        if reconnected {
            app.restore.rearm(&pair.id);
        }
        app.reset("ready");
        app.state.session.device.model = Some(model);
        app.state
            .session
            .report(&[4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0])
            .unwrap();
        let mut retry = Startup::default();
        app.replay_saved(None, &mut retry).await;
        assert_eq!(
            app.state.session.device.settings.get("cycle"),
            reconnected.then_some(&7)
        );
    }
    Ok(())
}

#[tokio::test]
async fn pinned_settings_return_once_while_their_mode_waits() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.prefs
        .set_preset(pair.preference_key(), Some(preset_for(model, 2)?));
    app.apply_preferences();

    let mut startup = Startup::default();
    app.replay_saved(None, &mut startup).await;
    // Noise Cancellation is unavailable with one AirPod.
    let session = &mut app.state.session;
    session.report(&[4, 0, 4, 0, 6, 0, 0, 1]).unwrap();
    session
        .report(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
        .unwrap();
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_none());
    let settings = &app.state.session.device.settings;
    for (key, pinned) in [("level", 50), ("personal", 1), ("conversation", 0)] {
        assert_eq!(settings.get(key), Some(&pinned), "{key}");
    }
    assert_eq!(settings["mode"], 3);

    // The level changes elsewhere before AACP retries on the same connection.
    app.reset("ready");
    app.state.session.device.model = Some(model);
    let mut retry = Startup::default();
    app.replay_saved(None, &mut retry).await;
    let session = &mut app.state.session;
    assert!(!session.device.settings.contains_key("level"));
    for (id, value) in [(0x0d, 3), (0x2e, 80)] {
        session
            .report(&[4, 0, 4, 0, 9, 0, id, value, 0, 0, 0])
            .unwrap();
    }
    session.report(&[4, 0, 4, 0, 6, 0, 0, 0]).unwrap();
    app.schedule_restore(&mut retry);
    assert!(retry.restore_at.is_some());
    app.restore_listening(&mut retry, None).await;
    let settings = &app.state.session.device.settings;
    assert_eq!((settings["mode"], settings["level"]), (2, 80));
    Ok(())
}

const ONE_ON: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x1b, 1, 0, 0, 0];
const ONE_OFF: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x1b, 2, 0, 0, 0];

fn saved_one(app: &mut App<'_>, value: u8) {
    let pair = ready_pair(app, Model::lookup("A3047").unwrap());
    app.prefs
        .remember_control(pair.preference_key(), "one", value);
    app.apply_preferences();
    app.state.demo = false;
}

#[tokio::test]
async fn one_airpod_replay_waits_for_the_initial_reading() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    for (saved, reading, expected) in [
        (1, ONE_ON, None),
        (0, ONE_ON, Some(0)),
        (1, ONE_OFF, Some(1)),
    ] {
        let mut app = app(&bus);
        saved_one(&mut app, saved);
        let mut startup = Startup::default();
        app.replay_saved(None, &mut startup).await;
        app.retry_waiting(&mut startup, None).await;
        assert_eq!(app.state.session.device.pending_edits.control("one"), None);
        app.state.session.report(&reading).unwrap();
        app.retry_waiting(&mut startup, None).await;
        assert!(app.pair_restore().waiting.is_empty());
        assert!(startup.one_at.is_none());
        assert_eq!(
            app.state.session.device.pending_edits.control("one"),
            expected
        );
        assert_eq!(app.state.readback_at.is_some(), expected.is_some());
    }
    Ok(())
}

#[tokio::test]
async fn missing_one_airpod_reading_replays_saved_zero_once_per_connection() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    saved_one(&mut app, 0);
    let mut startup = Startup::default();
    app.replay_saved(None, &mut startup).await;
    assert!(startup.one_at.is_some());
    // An unrelated failed write waits for a new frame or session.
    app.state.saved_controls.insert("press".into(), 2);
    app.pair_restore().waiting.insert("press".into(), 2);
    app.restore_one(&mut startup, None).await;
    assert_eq!(
        app.state.session.device.pending_edits.control("press"),
        None
    );
    assert_eq!(
        app.state.session.device.pending_edits.control("one"),
        Some(0)
    );
    assert_eq!(app.pair_restore().waiting.get("press"), Some(&2));
    assert!(!app.pair_restore().waiting.contains_key("one"));

    let mut retry = Startup::default();
    app.reset("ready");
    saved_one(&mut app, 0);
    app.replay_saved(None, &mut retry).await;
    assert!(retry.one_at.is_none());
    assert!(app.state.readback_at.is_none());
    Ok(())
}

#[tokio::test]
async fn manual_one_airpod_change_cancels_the_waiting_restore() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    saved_one(&mut app, 0);
    let mut startup = Startup::default();
    app.replay_saved(None, &mut startup).await;
    let (mut req, reply) = request("one", 1);
    req.target = app.state.current.clone();
    app.request(req, None, &mut startup).await?;
    reply.await??;
    assert!(startup.one_at.is_none());
    assert!(app.pair_restore().waiting.is_empty());
    assert_eq!(
        app.state.session.device.pending_edits.control("one"),
        Some(1)
    );
    Ok(())
}

#[test]
fn refresh_one_keeps_the_pair_replay_and_auto_resume() -> Result<()> {
    pulse::isolated(refresh_paused_pair)
}

#[tokio::main(flavor = "current_thread")]
async fn refresh_paused_pair() -> Result<()> {
    let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    saved_one(&mut app, 0);
    let id = app.state.current.clone().unwrap();
    let mut startup = Startup::default();
    app.state.session.report(&ONE_OFF).unwrap();
    app.replay_saved(None, &mut startup).await;
    app.consume_restore(&mut startup);
    let session = &mut app.state.session;
    session.sent("one", 0);
    session.expire_edits(session.edit_deadline().unwrap());
    assert_eq!(session.device.command("one", 1).unwrap(), ONE_ON);
    app.control("one", 1, None).await?;
    assert!(!app.can_refresh());
    let session = &mut app.state.session;
    session.expire_edits(session.edit_deadline().unwrap());
    app.publish()?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["canRefreshOne"], true);
    assert_eq!(state["device"]["sent"]["one"], 1);

    std::fs::write("volume", "40000\n")?;
    pulse::music_stream(false)?;
    report_positions(&mut app, [0, 0]).await;
    report_positions(&mut app, [0, 1]).await;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    let transparency = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];
    app.state.session.report(&transparency).unwrap();
    assert_eq!(app.state.session.device.settings["one"], 0);
    assert_eq!(app.state.session.device.available_modes(), [3]);

    let (mut req, reply) = request("refreshOne", 1);
    req.target = Some(id.clone());
    assert!(app.request(req, None, &mut startup).await?);
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["revision"], reply.await??);
    assert_eq!(state["status"], "starting");
    assert_eq!(state["canRefreshOne"], false);
    assert!(!claim(&mut app.restore, &id));
    let model = Model::lookup("A3047").unwrap();
    let mut other = Pair::simulated(1, model);
    other.connected = true;
    let pairs = vec![other, app.state.pairs[0].clone()];
    for status in ["starting", "unavailable"] {
        app.reset(status);
        app.use_pairs(Some(pairs.clone()));
        assert_eq!(app.state.current.as_ref(), Some(&id));
        app.reset("sync");
        assert!(app.state.session.report(&transparency).unwrap().connected);
    }
    app.state.session.device.model = Some(model);
    let mut retry = Startup::default();
    app.replay_saved(None, &mut retry).await;
    assert!(app.pair_restore().waiting.is_empty());
    assert_eq!(app.state.session.device.pending_edits.control("one"), None);
    assert!(!app.state.session.device.settings.contains_key("one"));
    app.state.session.report(&ONE_ON).unwrap();
    assert!(app.state.readback_at.is_none());
    // The second AirPod went back in while the control channel was opening.
    report_positions(&mut app, [0, 0]).await;
    assert!(app.restore.refreshing.is_none());
    let resumed = timeout(Duration::from_secs(1), calls.recv()).await?;
    assert_eq!(resumed, Some("Play"));
    report_positions(&mut app, [0, 1]).await;
    assert!(app.state.session.device.command("mode", 2).is_some());
    assert_eq!(app.state.session.device.settings["mode"], 3);
    Ok(())
}

#[tokio::test]
async fn refresh_one_rechecks_the_pair_microphone_and_other_edits() -> Result<()> {
    use crate::microphone::{Mode, Request as HdRequest};
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    saved_one(&mut app, 1);
    let mut startup = Startup::default();
    app.replay_saved(None, &mut startup).await;
    app.restore_one(&mut startup, None).await;
    let session = &mut app.state.session;
    session.expire_edits(session.edit_deadline().unwrap());
    assert!(app.can_refresh());
    let (mut req, _reply) = request("refreshOne", 1);
    req.target = Some("another-pair".into());
    assert!(app.link_request(&req, None, None).await.is_err());
    req.target = app.state.current.clone();
    app.state.microphone.demo(true);
    app.state.microphone.set(HdRequest::Enable, None).await?;
    assert!(app.link_request(&req, None, None).await.is_err());
    app.state.microphone.set(HdRequest::Off, None).await?;
    app.state.remembered_hd = Some(Mode::Plain);
    assert!(app.can_refresh(), "HD is still waiting for wear");
    app.state.microphone.demo_restore(app.state.remembered_hd);
    assert!(app.can_refresh(), "a ready automatic input can be restored");
    app.state.remembered_hd = None;
    assert!(!app.can_refresh(), "a session-only input would be lost");
    app.state.microphone.set(HdRequest::Off, None).await?;
    assert!(app.can_refresh());
    app.control("level", 50, None).await?;
    assert!(app.link_request(&req, None, None).await.is_err());
    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x2e, 50, 0, 0, 0])
        .unwrap();
    assert!(app.can_refresh());
    app.state.session.report(&ONE_ON).unwrap();
    assert!(app.link_request(&req, None, None).await.is_err());
    Ok(())
}

#[tokio::test]
async fn swipe_replay_compares_saved_choices_with_the_identified_interval() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    for (saved, expected) in [(2, None), (3, Some(3))] {
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3047").unwrap());
        app.prefs
            .remember_control(pair.preference_key(), "swipeInterval", saved);
        app.apply_preferences();
        app.state.demo = false;
        app.state.session = Session::new("sync", false);
        let mut startup = Startup::default();
        app.state
            .session
            .report(&[4, 0, 4, 0, 9, 0, 0x23, 1, 0, 0, 0])
            .unwrap();
        let mut info = vec![4, 0, 4, 0, 0x1d, 0, 2, 0xd5, 0, 4, 0];
        info.extend_from_slice(b"Demo\0A3047\0Test\0");
        app.state.session.report(&info).unwrap();
        app.replay_saved(None, &mut startup).await;
        let device = &app.state.session.device;
        assert_eq!(device.settings["swipeInterval"], 2);
        assert_eq!(device.pending_edits.control("swipeInterval"), expected);
    }
    Ok(())
}

#[tokio::test]
async fn a_successful_retry_clears_the_failed_replay_warning() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    for (key, value) in [("press", 0), ("one", 0)] {
        app.prefs
            .remember_control(pair.preference_key(), key, value);
    }
    app.apply_preferences();
    let send_failed = "Could not send command";
    // A failed microphone side is not retried on this link, so its warning stays.
    for (microphone, error) in [(true, send_failed), (false, "")] {
        app.state.session.device.settings.clear();
        app.pair_restore().failed.insert("press".into());
        if microphone {
            app.state.microphone_side = Some(2);
            app.pair_restore().replayed = true;
        }
        // The one-AirPod setting waits for its first Reading. It has not failed.
        app.pair_restore().waiting = [("press".into(), 0), ("one".into(), 0)].into();
        let mut startup = Startup {
            one_at: Some(Instant::now()),
            ..Default::default()
        };
        assert_eq!(shown_error(&mut app), send_failed);
        app.retry_waiting(&mut startup, None).await;
        assert_eq!(app.state.session.device.settings["press"], 0);
        assert_eq!(app.pair_restore().waiting, [("one".into(), 0)].into());
        assert_eq!(shown_error(&mut app), error);
        // Choosing a side again replaces the one that failed.
        app.choose_microphone_side(1, None).await?;
        assert_eq!(shown_error(&mut app), "");
    }
    Ok(())
}

#[tokio::test]
async fn forgetting_the_pair_drops_waiting_controls_and_their_warnings() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.pair_restore().waiting = [("press".into(), 1)].into();
    app.pair_restore().failed.insert("press".into());
    assert_eq!(shown_error(&mut app), "Could not send command");
    app.pair_restore().mode_unsent = true;
    assert_eq!(
        shown_error(&mut app),
        "Could not restore listening settings"
    );
    let (mut forget, _reply) = request("forgetPair", 1);
    forget.text = Some(pair.id);
    // The choices are gone even if erasing the history then fails the request.
    app.erase_pair(&forget, None).await?;
    assert!(app.pair_restore().waiting.is_empty());
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn pinning_other_settings_clears_the_warning_of_the_choice_they_replace() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.prefs
        .remember_control(pair.preference_key(), "level", 0);
    app.apply_preferences();
    for (id, value) in [(0x0d, 4), (0x2e, 80)] {
        let frame = [4, 0, 4, 0, 9, 0, id, value, 0, 0, 0];
        app.state.session.report(&frame).unwrap();
    }
    app.pair_restore().waiting = [("level".into(), 0)].into();
    app.pair_restore().failed.insert("level".into());
    assert_eq!(shown_error(&mut app), "Could not send command");
    let (mut pin, reply) = request("restore", 1);
    pin.target = Some(pair.id);
    app.request(pin, None, &mut Startup::default()).await?;
    reply.await??;
    assert_eq!(shown_error(&mut app), "");
    // Unpinning brings the choice back for the next connection, not for this one.
    assert!(app.pair_restore().waiting.is_empty());
    Ok(())
}

#[tokio::test]
async fn resolving_a_failed_microphone_side_also_ends_its_retry() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let model = Model::lookup("A3048").unwrap();
    for manual in [false, true] {
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, model);
        app.prefs.set_microphone_side(pair.preference_key(), 2);
        app.apply_preferences();
        app.pair_restore().replayed = true;
        let side = |value| [4, 0, 4, 0, 9, 0, 1, value, 0, 0, 0];
        app.state.session.report(&side(1)).unwrap();
        app.settle_microphone_side();
        assert_eq!(shown_error(&mut app), "Could not send command");
        if manual {
            app.choose_microphone_side(1, None).await?;
        } else {
            app.state.session.report(&side(2)).unwrap();
            app.settle_microphone_side();
        }
        assert_eq!(shown_error(&mut app), "");
        app.reset("ready");
        app.state.session.device.model = Some(model);
        app.replay_saved(None, &mut Startup::default()).await;
        assert!(!app.state.session.device.settings.contains_key("microphone"));
    }
    Ok(())
}

#[tokio::test]
async fn a_full_replay_ends_session_only_stem_consent() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    ready_pair(&mut app, model);
    app.control("stem", 1, None).await?;
    // A full replay starts from saved consent. A later retry cannot bring back the old opt-in.
    for session in ["first", "second"] {
        app.reset("ready");
        app.state.session.device.model = Some(model);
        app.replay_saved(None, &mut Startup::default()).await;
        assert!(!app.state.session.device.stem, "{session} AACP retry");
    }
    Ok(())
}
