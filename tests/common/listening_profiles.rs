use super::{
    Link, Model, Pair, Result, Startup, app, private_bus, ready_pair, request, shown_error,
};

fn mode(value: u8) -> [u8; 11] {
    [4, 0, 4, 0, 9, 0, 0x0d, value, 0, 0, 0]
}

fn level(value: u8) -> [u8; 11] {
    [4, 0, 4, 0, 9, 0, 0x2e, value, 0, 0, 0]
}

fn music_rule() -> super::Request {
    let (mut rule, _) = request("profileRule", 0);
    rule.text = Some("1:music".into());
    rule
}

fn closed_link(session: &bluer::Session) -> Result<(Link, std::os::unix::net::UnixDatagram)> {
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let (link, peer) = Link::local(device)?;
    peer.shutdown(std::net::Shutdown::Both)?;
    Ok((link, peer))
}

#[tokio::test]
async fn a_pending_mode_rejects_the_profile_before_the_first_write() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    let session = &mut app.state.session;
    session.report(&mode(2)).unwrap();
    session.report(&level(80)).unwrap();
    app.state.profiles.save(1, session)?;
    session.report(&mode(4)).unwrap();
    session.report(&level(20)).unwrap();
    session.sent("mode", 3);

    let error = app
        .apply(&request("profileApply", 1).0, None, None)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Listening mode change in progress");
    assert_eq!(app.state.session.pending_mode(), Some(3));
    assert_eq!(
        app.state.session.device.pending_edits.control("level"),
        None
    );
    assert_eq!(app.state.session.device.settings["level"], 20);
    Ok(())
}

#[tokio::test]
async fn profile_apply_keeps_the_first_write_when_the_channel_closes() -> Result<()> {
    use futures_util::FutureExt;

    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let (link, peer) = Link::local(device)?;
    let peer = tokio::net::UnixDatagram::from_std(peer)?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    let off = [4, 0, 4, 0, 9, 0, 0x28, 2, 0, 0, 0];
    let state = &mut app.state.session;
    state.report(&mode(2)).unwrap();
    state.report(&off).unwrap();
    app.state.profiles.save(1, state)?;
    state.report(&mode(3)).unwrap();
    state.report(&[4, 0, 4, 0, 9, 0, 0x28, 1, 0, 0, 0]).unwrap();

    // Disabling conversation restores the volume before the mode write. Hold that
    // restore behind a previous fade until the peer has received the first frame.
    let (release, held) = tokio::sync::oneshot::channel();
    let fade = tokio::spawn(async move {
        let _ = held.await;
        None
    });
    let worker = plasmapods::audio::Conversation::after_restore(bluer::Address([1; 6]), Some(fade));
    assert!(
        (0..32).any(|_| worker.limit(100, false).now_or_never().is_none()),
        "volume restore never blocked"
    );
    app.conversation = Some(worker);
    let close = async {
        let mut frame = [0; 32];
        let n = peer.recv(&mut frame).await.unwrap();
        assert_eq!(&frame[..n], &off);
        peer.shutdown(std::net::Shutdown::Both).unwrap();
        release.send(()).unwrap();
    };
    let (apply, _) = request("profileApply", 1);
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        tokio::join!(app.apply(&apply, Some(&link), None), close)
    })
    .await?;
    assert_eq!(result.unwrap_err().to_string(), "Could not send command");
    let state = &app.state.session;
    assert_eq!(state.device.pending_edits.control("conversation"), Some(0));
    assert_eq!(state.pending_mode(), None);
    Ok(())
}

#[tokio::test]
async fn a_matching_profile_clears_the_previous_mode_mismatch() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    let transparency = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];
    app.state.session.report(&transparency).unwrap();
    app.state.profiles.save(1, &app.state.session)?;

    app.control("mode", 2, None).await?;
    app.state.session.report(&transparency).unwrap();
    assert_eq!(
        shown_error(&mut app),
        "AirPods selected a different listening mode"
    );

    app.apply(&request("profileApply", 1).0, None, None).await?;
    assert_eq!(shown_error(&mut app), "");
    assert_eq!(app.state.session.pending_mode(), None);
    Ok(())
}

#[tokio::test]
async fn profile_apply_replaces_pending_zero_without_saving_over_it() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    for (desired, earlier) in [(49, false), (80, false), (49, true), (80, true)] {
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.prefs
            .remember_control(pair.preference_key(), "level", 0);
        app.apply_preferences();
        let session = &mut app.state.session;
        session.report(&mode(3)).unwrap();
        session.report(&level(desired)).unwrap();
        app.state.profiles.save(1, session)?;
        session.report(&level(49)).unwrap();
        if earlier {
            session.sent("level", 49);
        }
        session.sent("level", 0);
        if earlier {
            session.report(&level(49)).unwrap();
        }
        app.apply(&request("profileApply", 1).0, None, None).await?;
        let device = &app.state.session.device;
        assert_eq!(device.settings["level"], desired);
        assert_eq!(device.pending_edits.control("level"), None);
        app.apply_preferences();
        assert_eq!(app.state.saved_controls["level"], 0);
    }
    Ok(())
}

#[tokio::test]
async fn pinned_restore_preserves_pending_off_and_zero() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let session = &mut app.state.session;
    for (id, value) in [(0x0d, 3), (0x26, 1), (0x2e, 49)] {
        session
            .report(&[4, 0, 4, 0, 9, 0, id, value, 0, 0, 0])
            .unwrap();
    }
    app.prefs.set_preset(
        pair.preference_key(),
        Some(crate::preferences::Preset::capture(session)?),
    );
    session.sent("personal", 0);
    session.expire_edits(session.edit_deadline().unwrap());
    session.sent("level", 0);

    app.restore_listening(&mut Startup::default(), None).await;
    let edits = &app.state.session.device.pending_edits;
    assert_eq!(edits.control("personal"), Some(0));
    assert!(edits.is_unconfirmed("personal"));
    assert_eq!(edits.control("level"), Some(0));
    assert!(!edits.is_unconfirmed("level"));
    Ok(())
}

#[tokio::test]
async fn app_rule_preserves_sent_zero() -> Result<()> {
    switch_to_game(false).await
}

#[tokio::test]
async fn app_rule_preserves_unconfirmed_zero() -> Result<()> {
    switch_to_game(true).await
}

async fn switch_to_game(expired: bool) -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.on_application(Some("music".into()), None, None).await;
    let session = &mut app.state.session;
    let frame = |id, value| [4, 0, 4, 0, 9, 0, id, value, 0, 0, 0];
    for (id, value) in [(0x0d, 3), (0x26, 1), (0x28, 2), (0x2e, 49)] {
        session.report(&frame(id, value)).unwrap();
    }
    app.state.profiles.save(1, session)?;
    app.state.profiles.bind("1:game")?;
    session.device.settings.remove("conversation");
    session.report(&frame(0x26, 2)).unwrap();
    session.sent("level", 49);
    session.sent("level", 0);
    session.report(&frame(0x2e, 49)).unwrap();
    if expired {
        session.expire_edits(session.edit_deadline().unwrap());
    }
    app.pair_restore().trigger.manual();

    app.on_application(Some("game".into()), None, None).await;
    let device = &app.state.session.device;
    assert_eq!(device.pending_edits.control("level"), Some(0));
    assert_eq!(device.pending_edits.is_unconfirmed("level"), expired);
    assert_eq!(device.settings["personal"], 1);
    assert!(!device.settings.contains_key("conversation"));
    Ok(())
}

#[tokio::test]
async fn returning_to_a_connected_pair_preserves_its_manual_override() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let first = ready_pair(&mut app, model);
    let mut second = Pair::simulated(1, model);
    second.connected = true;
    let music = || Some("music".to_owned());
    app.state.simulate(model);
    let profiles = app
        .prefs
        .profiles
        .entry(first.preference_key())
        .or_default();
    profiles.save(1, &app.state.session)?;
    profiles.bind("1:music")?;
    app.apply_preferences();
    app.on_application(music(), None, None).await;
    let (mut manual, _) = request("mode", 3);
    manual.target = Some(first.id.clone());
    app.link_request(&manual, None, None).await?;
    assert_eq!(app.state.session.device.settings["mode"], 3);

    // Use the live catalog path with simulated pairs and no Bluetooth devices.
    app.state.demo = false;
    app.preferred = Some(second.id.clone());
    app.use_pairs(Some(vec![first.clone(), second.clone()]));
    assert_eq!(app.state.current, Some(second.id.clone()));
    assert_eq!(app.pair_restore().trigger.change(music()), Some("music"));
    app.preferred = Some(first.id.clone());
    app.use_pairs(Some(vec![first.clone(), second.clone()]));
    app.state.simulate(model);
    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 13, 3, 0, 0, 0])
        .unwrap();

    app.on_application(music(), None, None).await;
    assert_eq!(app.state.session.device.settings["mode"], 3);
    app.on_application(Some("game".into()), None, None).await;
    app.on_application(music(), None, None).await;
    assert_eq!(app.state.session.device.settings["mode"], 4);

    // The second pair disconnects while the first is selected.
    app.state.demo = false;
    app.refresh_pairs(Ok(Some(vec![first.clone()])));
    app.preferred = Some(second.id.clone());
    app.use_pairs(Some(vec![first, second]));
    assert_eq!(app.pair_restore().trigger.change(music()), Some("music"));
    Ok(())
}

#[tokio::test]
async fn a_demo_reconnect_starts_its_app_rule_again() {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let music = || Some("music".to_owned());
    app.pair_restore().trigger.change(music());
    app.reset("offline");
    app.reset("ready");
    let rule = app.pair_restore().trigger.change(music());
    assert_eq!(rule, Some("music"));
}

#[tokio::test]
async fn an_applied_profile_removes_the_warning_from_a_failed_rule() -> Result<()> {
    for automatic in [true, false] {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        let session = &mut app.state.session;
        for (slot, mode) in [(1, 2), (2, 3)] {
            session.report(&[4, 0, 4, 0, 9, 0, 0x0d, mode, 0, 0, 0]);
            app.state.profiles.save(slot, session)?;
        }
        app.state.profiles.bind("1:music")?;
        app.state.profiles.bind("2:game")?;
        // Noise Cancellation is unavailable while only one AirPod is worn.
        app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 1]);
        app.on_application(Some("music".into()), None, None).await;
        let error = "Could not apply listening profile";
        assert_eq!(shown_error(&mut app), error);

        // Transparency already matches the Reading, so nothing needs a write.
        if automatic {
            app.on_application(Some("game".into()), None, None).await;
        } else {
            let (mut apply, _) = request("profileApply", 2);
            apply.target.clone_from(&app.state.current);
            app.link_request(&apply, None, None).await?;
        }
        assert_eq!(shown_error(&mut app), "", "automatic: {automatic}");
    }
    Ok(())
}

#[tokio::test]
async fn a_blocked_rule_applies_once_its_mode_is_available() -> Result<()> {
    for manual in [false, true] {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        let model = Model::lookup("A3048").unwrap();
        ready_pair(&mut app, model);
        app.state.demo = false;
        let session = &mut app.state.session;
        session.report(&mode(2));
        session.report(&level(80));
        app.state.profiles.save(1, session)?;
        app.state.profiles.bind("1:music")?;

        // Music starts before the second AirPod is worn and before the first level Reading.
        ready_pair(&mut app, model);
        app.state.session.report(&mode(3));
        app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 1]);
        let music = || Some("music".to_owned());
        app.on_application(music(), None, None).await;
        assert_eq!(app.state.session.pending_mode(), None);
        if manual {
            let (mut choice, _) = request("mode", 3);
            choice.target.clone_from(&app.state.current);
            app.link_request(&choice, None, None).await?;
        }

        app.state.session.report(&level(50));
        app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 0]);
        app.on_application(music(), None, None).await;
        let expected = (!manual).then_some(2);
        assert_eq!(app.state.session.pending_mode(), expected);
        assert_eq!(
            app.state.session.device.pending_edits.control("level"),
            (!manual).then_some(80)
        );
        // The rule still applies only once while the same app plays.
        app.state.session.report(&mode(3));
        app.on_application(music(), None, None).await;
        assert_eq!(app.state.session.pending_mode(), None);
    }
    Ok(())
}

#[tokio::test]
async fn retrying_a_blocked_rule_respects_manual_choices_and_newer_warnings() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    let setting = |id, value| [4, 0, 4, 0, 9, 0, id, value, 0, 0, 0];
    let session = &mut app.state.session;
    session.report(&setting(0x0d, 2));
    session.report(&setting(0x26, 1));
    app.state.profiles.save(1, session)?;
    app.state.profiles.bind("1:music")?;
    session.report(&setting(0x0d, 3));
    app.state.profiles.save(2, session)?;
    app.state.profiles.bind("2:game")?;
    session.report(&setting(0x0d, 4));
    session.report(&[4, 0, 4, 0, 6, 0, 0, 1]);
    session.sent("personal", 0);
    let play = |name: &str| Some(name.to_owned());
    app.on_application(play("music"), None, None).await;

    // The choice made before Music started settles while the rule waits.
    let session = &mut app.state.session;
    session.report(&setting(0x26, 2));
    assert_eq!(shown_error(&mut app), "Could not apply listening profile");
    app.state.proximity = true;
    app.pair_restore().keys_failed = true;
    assert_eq!(shown_error(&mut app), "Could not request proximity keys");
    app.on_application(play("music"), None, None).await;
    assert_eq!(shown_error(&mut app), "Could not request proximity keys");
    app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 0]);
    app.on_application(None, None, None).await;
    assert_eq!(app.state.session.pending_mode(), None);
    app.on_application(play("music"), None, None).await;
    let session = &app.state.session;
    assert_eq!(session.pending_mode(), Some(2));
    assert_eq!(session.device.pending_edits.control("personal"), None);

    // The session waits for the manual choice before it polls the player again.
    app.state.session.report(&setting(0x0d, 4));
    app.on_application(play("game"), None, None).await;
    assert_eq!(app.state.session.pending_mode(), Some(3));
    app.state.session.report(&setting(0x0d, 3));
    let (mut manual, _) = request("mode", 4);
    manual.target.clone_from(&app.state.current);
    app.link_request(&manual, None, None).await?;
    let startup = Startup::default();
    assert!(!app.rules_enabled(&startup));
    app.state.session.report(&mode(4)).unwrap();
    assert!(app.rules_enabled(&startup));
    app.on_application(play("game"), None, None).await;
    assert_eq!(app.state.session.pending_mode(), None);
    app.on_application(play("music"), None, None).await;
    assert_eq!(app.state.session.pending_mode(), Some(2));
    Ok(())
}

#[tokio::test]
async fn cancelling_an_app_rule_clears_its_warning() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let keys = "Could not request proximity keys";
    for (action, value, blocked, expected) in [
        ("profileDelete", 1, true, ""),
        ("switch", 0, true, ""),
        ("personal", 0, true, ""),
        ("forgetPair", 1, true, ""),
        ("profileDelete", 1, true, keys),
        // A failed write is not retried, but its warning also belongs to the rule.
        ("profileDelete", 1, false, ""),
        ("switch", 0, false, ""),
        ("forgetPair", 1, false, ""),
    ] {
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.state.session.report(&mode(2));
        app.apply(&request("profileSave", 1).0, None, None).await?;
        app.apply(&music_rule(), None, None).await?;
        app.state.session.report(&mode(3));
        app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 1]);
        app.on_application(Some("music".into()), None, None).await;
        assert_eq!(shown_error(&mut app), "Could not apply listening profile");

        if !blocked {
            let trigger = &mut app.pair_restore().trigger;
            trigger.failed = trigger.blocked.take();
            assert_eq!(shown_error(&mut app), "Could not apply listening profile");
        }
        if !expected.is_empty() {
            app.prefs
                .update(Some(pair.preference_key()), "proximity", 1)?;
            app.state.proximity = true;
            app.pair_restore().keys_failed = true;
            assert_eq!(shown_error(&mut app), expected);
        }
        if action == "switch" {
            app.on_application(Some("other".into()), None, None).await;
        } else {
            let (mut req, _) = request(action, value);
            req.target.clone_from(&app.state.current);
            if action == "forgetPair" {
                req.text.clone_from(&req.target);
            }
            app.link_request(&req, None, None).await?;
        }
        assert_eq!(shown_error(&mut app), expected, "{action} {blocked}");
    }
    Ok(())
}

#[tokio::test]
async fn editing_another_profile_keeps_a_blocked_app_rule() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    for (action, slot, expected) in [
        ("profileSave", 2, Some(2)),
        ("profileRule", 2, Some(2)),
        ("profileDelete", 2, Some(2)),
        ("profileSave", 1, None),
        ("profileRule", 1, None),
        ("profileDelete", 1, None),
    ] {
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.state.session.report(&mode(2));
        for id in [1, 2] {
            app.apply(&request("profileSave", id).0, None, None).await?;
        }
        app.apply(&music_rule(), None, None).await?;
        app.state.session.report(&mode(3));
        app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 1]);
        let music = || Some("music".to_owned());
        app.on_application(music(), None, None).await;

        let (mut edit, _) = request(action, slot);
        edit.text = Some(format!("{slot}:game"));
        app.apply(&edit, None, None).await?;
        let warning = expected.map_or("", |_| "Could not apply listening profile");
        assert_eq!(shown_error(&mut app), warning, "{action} {slot}");

        app.state.demo = false;
        app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 0]);
        app.on_application(music(), None, None).await;
        assert_eq!(
            app.state.session.pending_mode(),
            expected,
            "{action} {slot}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_blocked_rule_keeps_its_warning_after_a_mode_reading() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.session.report(&mode(2));
    app.apply(&request("profileSave", 1).0, None, None).await?;
    app.apply(&music_rule(), None, None).await?;
    app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 1]);
    let warning = "Could not apply listening profile";
    // The AirPods switch to Transparency on their own with one bud in.
    app.state.session.report(&mode(3));
    app.on_application(Some("music".into()), None, None).await;
    assert_eq!(shown_error(&mut app), warning);
    // The next poll of the playing app is seconds away.
    app.state.session.report(&mode(3));
    assert_eq!(shown_error(&mut app), warning);
    // Matching Readings do not end the retry, so they do not clear its warning.
    app.state.session.report(&[4, 0, 4, 0, 6, 0, 0, 0]);
    app.state.session.report(&mode(2));
    app.update_readings(&mode(2));
    assert_eq!(shown_error(&mut app), warning);
    app.on_application(Some("music".into()), None, None).await;
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn choosing_the_settings_of_a_failed_rule_clears_its_warning() -> Result<()> {
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let (link, _peer) = closed_link(&session)?;
    let (cancelling, transparency) = (mode(2), mode(3));
    let (loud, quiet) = (level(80), level(20));
    let warning = "Could not apply listening profile";
    // The rule leaves out a level that is still being changed.
    for level_pending in [false, true] {
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.state.session.report(&cancelling);
        app.state.session.report(&loud);
        app.apply(&request("profileSave", 1).0, None, None).await?;
        app.apply(&music_rule(), None, None).await?;
        app.state.demo = false;
        app.state.session.report(&transparency).unwrap();
        app.state.session.report(&quiet);
        if level_pending {
            app.state.session.sent("level", 20);
        }
        assert!(app.rules_enabled(&Startup::default()));
        app.on_application(Some("music".into()), Some(&link), None)
            .await;
        assert_eq!(shown_error(&mut app), warning);

        let level = if level_pending { quiet } else { loud };
        let steps = [(level, warning), (mode(4), warning), (cancelling, "")];
        for (step, (frame, error)) in steps.into_iter().enumerate() {
            app.state.session.report(&frame);
            app.update_readings(&frame);
            assert_eq!(shown_error(&mut app), error, "{level_pending} {step}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_blocked_rule_keeps_its_warning_across_a_control_retry() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    let one_bud = [4, 0, 4, 0, 6, 0, 0, 1];
    app.state.session.report(&mode(2));
    app.apply(&request("profileSave", 1).0, None, None).await?;
    app.apply(&music_rule(), None, None).await?;
    app.state.demo = false;
    app.state.session.report(&one_bud);
    app.state.session.report(&mode(3));
    app.on_application(Some("music".into()), None, None).await;
    assert!(app.pair_restore().trigger.blocked.is_some());

    app.reset("unavailable");
    app.use_pairs(Some(vec![pair]));
    app.reset("sync");
    app.state.session.device.model = Some(model);
    app.state.session.report(&one_bud);
    app.state.session.report(&mode(3));
    app.on_application(None, None, None).await;
    assert_eq!(shown_error(&mut app), "Could not apply listening profile");
    app.on_application(Some("other".into()), None, None).await;
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn a_failed_rule_does_not_wait_for_a_setting_it_could_not_apply() -> Result<()> {
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let (link, _peer) = closed_link(&session)?;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    ready_pair(&mut app, model);
    app.state.demo = false;
    let session = &mut app.state.session;
    session.report(&mode(2));
    session.report(&level(80));
    app.state.profiles.save(1, session)?;
    app.state.profiles.bind("1:music")?;

    // In the next session only the mode has a Reading when the write fails.
    ready_pair(&mut app, model);
    app.state.session.report(&mode(3));
    app.on_application(Some("music".into()), Some(&link), None)
        .await;
    assert_eq!(shown_error(&mut app), "Could not apply listening profile");

    app.state.session.report(&mode(2));
    app.update_readings(&mode(2));
    assert_eq!(shown_error(&mut app), "");
    assert!(app.state.profiles.get(1)?.covers("level"));
    Ok(())
}

#[tokio::test]
async fn a_failed_rule_warns_after_retry_until_matched_or_cancelled() -> Result<()> {
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let (link, _peer) = closed_link(&session)?;
    let model = Model::lookup("A3048").unwrap();
    for cancelled in [false, true] {
        let mut app = app(&bus);
        ready_pair(&mut app, model);
        app.state.demo = false;
        app.state.session.report(&mode(2));
        app.state.session.report(&level(80));
        app.state.profiles.save(1, &app.state.session)?;
        app.state.profiles.bind("1:music")?;
        app.state.session.report(&mode(3)).unwrap();
        assert!(app.rules_enabled(&Startup::default()));
        app.on_application(Some("music".into()), Some(&link), None)
            .await;
        assert!(app.pair_restore().trigger.failed.is_some());
        if cancelled {
            app.cancel_rule();
        }
        app.reset("unavailable");
        app.reset("sync");
        app.state.session.device.model = Some(model);
        app.state.session.report(&mode(3));
        app.update_readings(&mode(3));
        assert_eq!(shown_error(&mut app).is_empty(), cancelled);
        app.state.session.report(&mode(2));
        app.update_readings(&mode(2));
        assert_eq!(shown_error(&mut app).is_empty(), cancelled);
        for value in [20, 80] {
            app.state.session.report(&level(value));
            app.update_readings(&level(value));
            assert_eq!(shown_error(&mut app).is_empty(), cancelled || value == 80);
        }
    }
    Ok(())
}
