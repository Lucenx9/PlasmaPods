use super::*;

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
        app.state.session.report(&low).unwrap().low_charge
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
    assert!(opened["openedAt"].is_number());
    for enabled in [0, 1] {
        app.preference("lidPopup", enabled)?;
        app.publish()?;
        assert!(snapshot(&app)["openedAt"].is_null());
        assert_eq!(snapshot(&app)["levels"], opened["levels"]);
    }
    Ok(())
}
