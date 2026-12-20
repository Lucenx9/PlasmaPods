use super::*;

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

    let mut startup = app.startup()?;
    app.replay_saved(None, &mut startup).await;
    app.finish_replay(&mut startup);
    assert_eq!(startup.deferred.get("optimized"), Some(&0));
    assert_eq!(app.state.session.device.settings["conversation"], 1);
    let press = [4, 0, 4, 0, 0x19, 0, 6, 1];
    assert!(app.state.session.device.press(&press).is_some());
    app.control("conversation", 0, None).await?;

    // Retry AACP before receiving the first charge limit Reading.
    app.reset("ready");
    app.state.session.device.model = Some(model);
    let mut retry = app.startup()?;
    app.replay_saved(None, &mut retry).await;
    assert_eq!(retry.deferred.get("optimized"), Some(&0));
    assert!(app.state.session.device.press(&press).is_some());
    assert_eq!(app.state.session.device.settings.get("conversation"), None);

    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x3b, 1, 0, 0, 0])
        .unwrap();
    app.retry_deferred(&mut retry, None).await;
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
    let mut startup = app.startup()?;
    app.replay_saved(None, &mut startup).await;
    app.finish_replay(&mut startup);
    assert_eq!(startup.deferred.get("cycle"), Some(&7));
    let (mut req, reply) = request("remember.allowOff", 1);
    req.target = Some(pair.id.clone());
    app.request(req, None, &mut startup).await?;
    reply.await??;
    assert!(startup.deferred.is_empty());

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
        let mut retry = app.startup()?;
        app.replay_saved(None, &mut retry).await;
        assert_eq!(
            app.state.session.device.settings.get("cycle"),
            reconnected.then_some(&7)
        );
    }
    Ok(())
}
