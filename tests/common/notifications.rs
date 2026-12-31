use super::*;

// The level a live session would announce for this report.
fn low_charge(app: &mut App<'_>, frame: &[u8]) -> Option<u8> {
    app.state.session.report(frame).unwrap();
    app.low_charge(frame)
}

#[tokio::test]
async fn control_retries_keep_alerts_preset_and_app_profile_until_disconnect() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.preference("alerts", 1)?;
    let low = [4, 0, 4, 0, 4, 0, 1, 2, 1, 20, 2, 0];
    assert_eq!(low_charge(&mut app, &low), Some(20));
    app.reset("unavailable");
    app.use_pairs(Some(vec![pair.clone()]));
    app.reset("sync");
    assert_eq!(low_charge(&mut app, &low), None);

    claim(&mut app.restore, "demo-0");
    assert_eq!(
        app.pair_restore().trigger.change(Some("music".into())),
        Some("music")
    );
    let (tx, rx) = mpsc::channel(1);
    app.rx = rx;
    let (refresh, reply) = request("refresh", 1);
    tx.send(refresh).await?;
    app.retry_bluez_read(
        anyhow::anyhow!("synthetic read timeout"),
        &mut connection::LinkRetry::default(),
        std::future::ready(()),
    )
    .await?;
    reply.await??;
    assert!(app.tx.borrow().json.contains(r#""status":"radio""#));
    // The AirPods stayed connected, so the next read resumes the same link.
    assert_eq!(app.state.current.as_deref(), Some("demo-0"));
    assert!(!claim(&mut app.restore, "demo-0"));
    assert_eq!(
        app.pair_restore().trigger.change(Some("music".into())),
        None
    );
    app.use_pairs(Some(vec![pair.clone()]));
    app.reset("sync");
    assert_eq!(low_charge(&mut app, &low), None);

    let mut offline = pair.clone();
    offline.connected = false;
    app.use_pairs(Some(vec![offline]));
    app.use_pairs(Some(vec![pair]));
    app.reset("sync");
    assert_eq!(low_charge(&mut app, &low), Some(20));

    let mut other = Pair::simulated(1, Model::lookup("A3048").unwrap());
    other.connected = true;
    app.prefs
        .update(Some(other.preference_key()), "alerts", 1)?;
    app.use_pairs(Some(vec![other]));
    app.reset("sync");
    assert_eq!(low_charge(&mut app, &low), Some(20));
    Ok(())
}

#[tokio::test]
async fn pair_selection_does_not_repeat_a_battery_threshold() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let mut first = Pair::simulated(0, model);
    let mut second = Pair::simulated(1, model);
    first.connected = true;
    second.connected = true;
    app.prefs
        .update(Some(first.preference_key()), "alerts", 1)?;
    app.prefs
        .update(Some(second.preference_key()), "alerts", 1)?;
    let low = [4, 0, 4, 0, 4, 0, 1, 2, 1, 20, 2, 0];

    let mut select = |pair: &Pair| {
        app.preferred = Some(pair.id.clone());
        app.use_pairs(Some(vec![first.clone(), second.clone()]));
        assert_eq!(app.state.current.as_ref(), Some(&pair.id));
        assert!(app.state.pairs.iter().all(|pair| pair.connected));
        app.reset("sync");
        low_charge(&mut app, &low)
    };
    assert_eq!(select(&first), Some(20));
    assert_eq!(select(&first), None, "control socket retry");
    assert_eq!(
        select(&second),
        Some(20),
        "first warning for the second pair"
    );
    assert_eq!(
        select(&first),
        None,
        "the first pair stayed connected at 20%"
    );
    Ok(())
}

#[tokio::test]
async fn only_turning_alerts_off_for_this_pair_repeats_its_battery_notice() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let mut quiet = Pair::simulated(1, model);
    quiet.connected = true;
    let pair = ready_pair(&mut app, model);
    let low = [4, 0, 4, 0, 4, 0, 1, 2, 1, 20, 2, 0];
    let worn = [4, 0, 4, 0, 6, 0, 0, 0];
    assert_eq!(low_charge(&mut app, &low), None);
    app.preference("alerts", 1)?;
    assert_eq!(low_charge(&mut app, &worn), None, "not a battery report");
    assert_eq!(low_charge(&mut app, &low), Some(20));
    // Another change, or the same choice again, keeps what was already announced.
    app.preference("osd", 1)?;
    app.preference("alerts", 1)?;
    assert_eq!(low_charge(&mut app, &low), None);
    // The second pair has its alerts off.
    for id in [&quiet.id, &pair.id] {
        app.preferred = Some(id.clone());
        app.use_pairs(Some(vec![pair.clone(), quiet.clone()]));
        assert_eq!(app.state.current.as_ref(), Some(id));
        assert_eq!(low_charge(&mut app, &low), None);
    }
    app.preference("alerts", 0)?;
    app.preference("alerts", 1)?;
    assert_eq!(low_charge(&mut app, &low), Some(20));
    Ok(())
}

#[tokio::test]
async fn disabling_lid_popups_discards_the_opening_but_keeps_levels() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.preference("proximity", 1)?;
    app.preference("lidPopup", 1)?;
    app.nearby.demo_lid(&pair.id, false, true);
    app.nearby.demo_lid(&pair.id, true, true);
    app.publish()?;
    let snapshot = |app: &App<'_>| serde_json::to_value(&app.state.nearby[&pair.id]).unwrap();
    let opened = snapshot(&app);
    assert_eq!(opened["levels"], serde_json::json!([47, 90, 68]));
    assert!(opened["openedAt"].is_number());
    for enabled in [0, 1] {
        app.preference("lidPopup", enabled)?;
        app.publish()?;
        assert!(snapshot(&app)["openedAt"].is_null());
        assert_eq!(snapshot(&app)["levels"], opened["levels"]);
    }
    Ok(())
}
