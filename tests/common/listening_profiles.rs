use super::{Model, Pair, Result, app, private_bus, ready_pair, request};

#[tokio::test]
async fn profile_apply_replaces_pending_zero_without_saving_over_it() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let level = |value| [4, 0, 4, 0, 9, 0, 0x2e, value, 0, 0, 0];
    for (desired, earlier) in [(49, false), (80, false), (49, true), (80, true)] {
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.prefs
            .remember_control(pair.preference_key(), "level", 0);
        app.apply_preferences();
        let session = &mut app.state.session;
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
            .unwrap();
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

    app.restore_listening(None).await;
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
    app.trigger.manual();
    session.report(&frame(0x2e, 49)).unwrap();
    if expired {
        session.expire_edits(session.edit_deadline().unwrap());
    }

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
    assert_eq!(app.trigger.change(music()), Some("music"));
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
    assert_eq!(app.trigger.change(music()), Some("music"));
    Ok(())
}
