//! Changes that the AirPods confirm only when a control session opens.
use super::*;

// AirPods Pro 2 answer a change only on a new control session (docs/compatibility.md).
#[tokio::test]
async fn any_change_the_airpods_can_report_offers_a_refresh() -> Result<()> {
    if control_saving::private_store().await?.is_none() {
        return Ok(());
    }
    for (key, value, code, bytes) in [
        ("swipeInterval", 2, 0x23, [1, 0]),
        ("hold", 1, 0x18, [1, 0]),
        ("press", 2, 0x17, [2, 0]),
        ("chime", 15, 0x1f, [15, 0x50]),
        ("calls", 1, 0x24, [0, 2]),
        ("swipe", 0, 0x25, [2, 0]),
    ] {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3047").unwrap());
        app.state.demo = false;
        let mut startup = Startup::default();
        app.replay_saved(None, &mut startup).await;
        app.choose_control(key, value, None).await?;
        app.publish()?;
        assert_eq!(published(&app)["canRefresh"], false, "{key} is still sent");
        let session = &mut app.state.session;
        session.expire_edits(session.edit_deadline().unwrap());
        app.publish()?;
        assert_eq!(published(&app)["canRefresh"], true, "{key}");
        // Older widgets show this one next to the one-AirPod switch.
        assert_eq!(published(&app)["canRefreshOne"], false, "{key}");

        let (mut req, reply) = request("refreshOne", 1);
        req.target = app.state.current.clone();
        assert!(app.request(req, None, &mut startup).await?, "{key}");
        reply.await??;
        app.reset("sync");
        app.state.session.device.model = Model::lookup("A3047");
        app.replay_saved(None, &mut Startup::default()).await;
        let session = &mut app.state.session;
        assert!(
            !session.device.pending_edits.has_controls(),
            "{key} repeats"
        );
        let [a, b] = bytes;
        session
            .report(&[4, 0, 4, 0, 9, 0, code, a, b, 0, 0])
            .unwrap();
        assert_eq!(session.device.settings[key], value);
        app.publish()?;
        assert_eq!(published(&app)["canRefresh"], false, "{key} is confirmed");
    }
    Ok(())
}

#[tokio::test]
async fn a_change_the_airpods_may_never_report_needs_a_reading_first() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3047").unwrap());
    app.state.demo = false;
    app.replay_saved(None, &mut Startup::default()).await;
    for (key, value) in [("cycle", 14), ("allowOff", 0), ("microphone", 1)] {
        app.control(key, value, None).await?;
    }
    let session = &mut app.state.session;
    session.expire_edits(session.edit_deadline().unwrap() + Duration::from_secs(1));
    assert!(session.device.pending_edits.is_unconfirmed("cycle"));
    assert!(!app.can_refresh());
    // These AirPods do report the cycle, so a fresh session can confirm it.
    let session = &mut app.state.session;
    session
        .report(&[4, 0, 4, 0, 9, 0, 0x1a, 6, 0, 0, 0])
        .unwrap();
    app.control("cycle", 14, None).await?;
    let session = &mut app.state.session;
    session.expire_edits(session.edit_deadline().unwrap());
    assert!(app.can_refresh());
    Ok(())
}

// On these AirPods a second write would only turn a confirmed setting into an unconfirmed one.
#[tokio::test]
async fn choosing_a_confirmed_value_again_saves_it_without_a_write() -> Result<()> {
    if control_saving::private_store().await?.is_none() {
        return Ok(());
    }
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3047").unwrap());
    app.state.demo = false;
    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x17, 1, 0, 0, 0])
        .unwrap();
    app.pair_restore().waiting.insert("press".into(), 2);

    app.choose_control("press", 1, None).await?;
    let device = &app.state.session.device;
    assert_eq!(device.pending_edits.control("press"), None);
    assert_eq!(app.state.saved_controls.get("press"), Some(&1));
    assert!(!app.pair_restore().waiting.contains_key("press"));

    // An unanswered change can still take effect, so going back needs a write.
    app.choose_control("press", 2, None).await?;
    app.choose_control("press", 1, None).await?;
    let device = &app.state.session.device;
    assert_eq!(device.pending_edits.control("press"), Some(1));
    Ok(())
}

// AirPods Pro 3 can keep Allow Off without ever reporting it (docs/compatibility.md).
#[tokio::test]
async fn a_permission_survives_a_control_channel_retry_unless_the_airpods_refused_it() -> Result<()>
{
    if control_saving::private_store().await?.is_none() {
        return Ok(());
    }
    for (case, before, session_only, between, after, available) in [
        ("unanswered", None, None, None, None, true),
        ("refused before the retry", Some(2), None, None, None, false),
        (
            "turned off for this session",
            None,
            Some(0),
            None,
            None,
            false,
        ),
        (
            "refused before identification",
            None,
            None,
            Some(2),
            None,
            false,
        ),
        ("refused after the retry", None, None, None, Some(2), false),
    ] {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3063").unwrap());
        app.state.demo = false;
        app.replay_saved(None, &mut Startup::default()).await;
        app.choose_control("allowOff", 1, None).await?;
        let reading = |byte| [4, 0, 4, 0, 9, 0, 0x34, byte, 0, 0, 0];
        if let Some(byte) = before {
            app.state.session.report(&reading(byte)).unwrap();
        }
        if let Some(value) = session_only {
            app.control("allowOff", value, None).await?;
        }
        // The channel can fail again before the model is known.
        app.reset("unavailable");
        if let Some(byte) = between {
            app.state.session.report(&reading(byte)).unwrap();
        }
        app.reset("sync");
        app.state.session.device.model = Model::lookup("A3063");
        app.replay_saved(None, &mut Startup::default()).await;
        assert!(app.state.session.edit_deadline().is_none(), "sent again");
        if let Some(byte) = after {
            app.state.session.report(&reading(byte)).unwrap();
        }
        let modes = app.state.session.device.available_modes();
        assert_eq!(modes.contains(&1), available, "{case}");
        // The widget prefers a pending edit, then a Reading, over the saved choice.
        app.publish()?;
        let device = &published(&app)["device"];
        let pending = &device["pendingEdits"]["allowOff"]["value"];
        let shown = pending.as_u64().or(device["settings"]["allowOff"].as_u64());
        assert_eq!(shown, Some(available.into()), "{case}");
        assert_eq!(app.state.saved_controls["allowOff"], 1, "{case}");
    }
    Ok(())
}

// The permission goes out after the last frame, so no Reading follows to retry the mode.
#[tokio::test]
async fn restoring_one_airpod_permission_also_restores_its_mode() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    for (key, value) in [("one", 1), ("mode", 2)] {
        app.prefs
            .remember_control(pair.preference_key(), key, value);
    }
    app.apply_preferences();
    let mut startup = Startup::default();
    app.replay_saved(None, &mut startup).await;
    let session = &mut app.state.session;
    session.report(&[4, 0, 4, 0, 6, 0, 0, 1]).unwrap();
    session
        .report(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
        .unwrap();
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_none());
    app.restore_one(&mut startup, None).await;
    assert!(startup.restore_at.is_some());
    Ok(())
}

fn published(app: &App<'_>) -> serde_json::Value {
    serde_json::from_str(&app.tx.borrow().json).unwrap()
}
