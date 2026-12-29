use super::*;

fn auto_connect_pairs(
    session: &bluer::Session,
    addr: Address,
) -> anyhow::Result<([Pair; 2], Preferences)> {
    let model = plasmapods::Model::lookup("A3048").unwrap();
    let mut pairs = [Pair::simulated(1, model), Pair::simulated(2, model)];
    pairs[0].device = Some(session.adapter("hci0")?.device(addr)?);
    let mut prefs = Preferences::default();
    for key in ["proximity", "autoConnect"] {
        prefs.update(Some(addr.to_string()), key, 1)?;
    }
    Ok((pairs, prefs))
}

#[tokio::test]
async fn configured_auto_connect_respects_other_pairs_and_manual_disconnect() -> anyhow::Result<()>
{
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let mut service = Service::new(&bus);
    let addr = Address([1; 6]);
    let (mut pairs, prefs) = auto_connect_pairs(&session, addr)?;
    let generation = |s: &Service| s.settings.borrow().targets[&addr].connect_generation;
    service.configure(&pairs, &prefs);
    let first = generation(&service);
    assert!(first.is_some());
    service.configure(&pairs, &prefs);
    assert_eq!(generation(&service), first);

    pairs[1].connected = true;
    service.configure(&pairs, &prefs);
    assert_eq!(generation(&service), None);
    pairs[1].connected = false;
    service.configure(&pairs, &prefs);
    let restored = generation(&service);
    assert!(restored.is_some() && restored != first);
    let disconnects = |s: &Service| s.settings.borrow().targets[&addr].disconnects;
    for (connected, expected) in [(true, 0), (false, 1), (false, 1), (true, 1), (false, 2)] {
        pairs[0].connected = connected;
        service.configure(&pairs, &prefs);
        assert_eq!(disconnects(&service), expected);
    }
    service.inhibit(addr);
    assert_eq!(generation(&service), None);
    service.configure(&pairs, &prefs);
    assert_eq!(generation(&service), None);
    Ok(())
}

#[tokio::test]
async fn link_loss_requires_continuous_permission_on_the_same_adapter() -> anyhow::Result<()> {
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let mut service = Service::new(&bus);
    let addr = Address([1; 6]);
    let (mut pairs, mut prefs) = auto_connect_pairs(&session, addr)?;
    let generation = |s: &Service| s.settings.borrow().targets[&addr].connect_generation;
    let loss = |s: &Service| s.settings.borrow().loss.map(|loss| loss.pair);
    assert_eq!(loss(&service), None);
    pairs[0].connected = true;
    service.configure(&pairs, &prefs);
    pairs[0].connected = false;
    service.configure_after(&pairs, &prefs, Some(addr));
    assert_eq!(loss(&service), Some(addr));
    service.configure(&pairs, &prefs);
    assert_eq!(loss(&service), Some(addr));
    pairs[0].device = Some(session.adapter("hci1")?.device(addr)?);
    service.configure(&pairs, &prefs);
    assert_eq!(
        loss(&service),
        None,
        "a different adapter inherited the timeout"
    );
    pairs[0].connected = true;
    service.configure(&pairs, &prefs);
    pairs[0].connected = false;
    service.configure_after(&pairs, &prefs, Some(addr));
    assert_eq!(loss(&service), Some(addr));
    pairs[1].connected = true;
    service.configure(&pairs, &prefs);
    assert_eq!(loss(&service), None);
    pairs[1].connected = false;
    service.configure(&pairs, &prefs);
    assert_eq!(loss(&service), None);
    pairs[0].connected = true;
    service.configure(&pairs, &prefs);
    prefs.update(Some(addr.to_string()), "autoConnect", 0)?;
    pairs[0].connected = false;
    service.configure_after(&pairs, &prefs, Some(addr));
    assert_eq!(loss(&service), None);
    prefs.update(Some(addr.to_string()), "autoConnect", 1)?;
    service.configure(&pairs, &prefs);
    assert_eq!(loss(&service), None);
    pairs[0].connected = true;
    service.configure(&pairs, &prefs);
    service.inhibit(addr);
    pairs[0].connected = false;
    service.configure_after(&pairs, &prefs, Some(addr));
    assert_eq!(loss(&service), None);
    assert_eq!(generation(&service), None);
    service.configure(&pairs, &prefs);
    assert_eq!(generation(&service), None);
    Ok(())
}

#[tokio::test]
async fn forgetting_keys_cancels_link_recovery_immediately() -> anyhow::Result<()> {
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let wallet = Connection::session().await?;
    let mut notices = desktop(&wallet).await;
    let mut service = Service::new(&bus);
    let addr = Address([1; 6]);
    let (mut pairs, prefs) = auto_connect_pairs(&session, addr)?;
    let loss = |s: &Service| s.settings.borrow().loss.map(|loss| loss.pair);
    pairs[0].connected = true;
    service.configure(&pairs, &prefs);
    pairs[0].connected = false;
    service.configure_after(&pairs, &prefs, Some(addr));
    assert_eq!(loss(&service), Some(addr));
    service.forget(addr, 1);
    assert_eq!(loss(&service), None);
    let (_, msg) = tokio::time::timeout(Duration::from_secs(2), notices.recv())
        .await?
        .unwrap();
    assert!(msg.contains("removed"));
    Ok(())
}
