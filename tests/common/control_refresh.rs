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
        ("chime", 0, 0x1f, [0, 0x50]),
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

fn published(app: &App<'_>) -> serde_json::Value {
    serde_json::from_str(&app.tx.borrow().json).unwrap()
}
