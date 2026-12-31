use super::*;
use crate::session::{
    connection::link_retry::tests::{WAIT, listen, reconnect},
    lifecycle::{claim, ready_pair, shown_error},
};

#[tokio::test]
async fn catalog_disconnect_ends_the_active_app_override() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    app.state.demo = false;
    let first = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
    app.use_pairs(Some(vec![first.clone()]));
    app.pair_restore().trigger.change(Some("music".into()));
    let mut offline = first.clone();
    offline.connected = false;
    assert!(!app.refresh_pairs(Ok(Some(vec![offline]))));
    // Connected again by the time the outer loop refreshes the catalog.
    app.use_pairs(Some(vec![first]));
    assert_eq!(
        app.pair_restore().trigger.change(Some("music".into())),
        Some("music")
    );
    Ok(())
}

#[tokio::test]
async fn switch_preserves_the_app_override_only_without_a_reconnect() -> Result<()> {
    let model = plasmapods::Model::lookup("A3048").unwrap();
    let first = Pair::simulated(0, model);
    let mut second = Pair::simulated(1, model);
    second.connected = true;
    let pairs = || Some(vec![first.clone(), second.clone()]);
    let music = || Some("music".to_owned());

    for reconnected in [false, true] {
        let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
        let mut app = app(&bus);
        app.state.demo = false;
        app.state.current = Some(first.id.clone());
        app.pair_restore().trigger.change(music());
        app.pair_restore().trigger.manual();
        claim(&mut app.restore, &first.id);
        claim(&mut app.restore, &second.id);
        app.preferred = Some(second.id.clone());
        if reconnected {
            reconnect(&bus).await?;
            timeout(WAIT, retry.device_ready()).await?;
        }

        // The refreshed catalog still shows both pairs connected.
        app.select_link(pairs(), &mut retry).await;
        assert_eq!(app.state.current.as_ref(), Some(&second.id));
        assert!(!claim(&mut app.restore, &second.id));
        app.preferred = Some(first.id.clone());
        app.select_link(pairs(), &mut retry).await;
        assert_eq!(
            app.pair_restore().trigger.change(music()),
            reconnected.then_some("music")
        );
        assert_eq!(claim(&mut app.restore, &first.id), reconnected);
    }
    Ok(())
}

#[tokio::test]
async fn reconnect_during_bluez_retry_rearms_the_pair() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
    let mut app = app(&bus);
    app.state.current = Some("demo-0".into());
    claim(&mut app.restore, "demo-0");
    claim(&mut app.restore, "demo-1");
    app.pair_restore().trigger.change(Some("music".into()));
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    app.rx = rx;
    let mut state = app.tx.subscribe();
    let during_retry = async {
        state.changed().await?;
        assert!(state.borrow().json.contains(r#""status":"radio""#));
        reconnect(&bus).await?;
        let (refresh, reply) = request("refresh", 1);
        tx.send(refresh).await?;
        reply.await?
    };
    let error = anyhow::anyhow!("synthetic read timeout");
    timeout(WAIT, async {
        tokio::try_join!(
            app.retry_bluez_read(error, &mut retry, std::future::ready(())),
            during_retry
        )
    })
    .await??;
    app.sync_restore(&mut retry).await?;
    assert!(claim(&mut app.restore, "demo-0"));
    assert!(!claim(&mut app.restore, "demo-1"));
    assert_eq!(
        app.pair_restore().trigger.change(Some("music".into())),
        Some("music")
    );
    Ok(())
}

#[tokio::test]
async fn restore_waits_for_the_device_to_flush_its_reconnect() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::PendingReconnect).await?;
    let mut app = app(&bus);
    app.state.current = Some("demo-0".into());
    claim(&mut app.restore, "demo-0");
    app.pair_restore().waiting.insert("level".into(), 0);
    app.pair_restore().failed.insert("level".into());
    app.reset("sync");
    app.publish()?;
    let shown = app.tx.subscribe();
    assert!(shown.borrow().json.contains("Could not send command"));
    app.sync_restore(&mut retry).await?;
    assert!(claim(&mut app.restore, "demo-0"));
    // The warning belonged to the connection that ended.
    assert!(!shown.borrow().json.contains("Could not send command"));
    Ok(())
}

#[tokio::test]
async fn queued_reconnect_clears_the_previous_profile_warning() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::PendingReconnect).await?;
    let mut app = app(&bus);
    app.state.current = Some("demo-0".into());
    app.state
        .simulate(plasmapods::Model::lookup("A3048").unwrap());
    app.state.demo = false;
    app.pair_restore().trigger.failed =
        Some(crate::preferences::Preset::capture(&app.state.session)?);
    app.reset("sync");
    assert_eq!(shown_error(&mut app), "Could not apply listening profile");
    app.sync_restore(&mut retry).await?;
    assert!(app.pair_restore().trigger.failed.is_none());
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn fast_reconnect_rearms_the_pair_preset_once() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
    let mut app = app(&bus);
    app.state.current = Some("demo-0".into());
    app.state.restore = true;
    app.consume_restore(&mut Startup::default());
    // The socket can open before zbus queues the reconnect notification.
    reconnect(&bus).await?;
    app.sync_restore(&mut retry).await?;
    assert!(!app.pair_restore().mode_done);
    app.consume_restore(&mut Startup::default());
    retry.attempt(reconnect(&bus)).await?;
    app.sync_restore(&mut retry).await?;
    assert!(!app.pair_restore().mode_done);
    app.consume_restore(&mut Startup::default());
    // A control-channel failure alone must leave manual changes intact.
    assert!(
        retry
            .attempt::<()>(async { anyhow::bail!("AACP only") })
            .await
            .is_err()
    );
    retry.failed(true);
    app.sync_restore(&mut retry).await?;
    assert!(app.pair_restore().mode_done);
    Ok(())
}

#[tokio::test]
async fn allowing_off_keeps_a_failed_cycle_that_excludes_off() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3063").unwrap());
    app.state.demo = false;
    app.prefs
        .remember_control(pair.preference_key(), "cycle", 6);
    app.apply_preferences();
    let mut startup = Startup::default();
    let (link, peer) = Link::local(device.clone())?;
    drop(peer);
    app.replay_saved(Some(&link), &mut startup).await;
    assert_eq!(shown_error(&mut app), "Could not send command");

    // Sends work again. The user enables Off before the next Reading.
    let (link, peer) = Link::local(device)?;
    let (mut req, reply) = request("remember.allowOff", 1);
    req.target = Some(pair.id);
    app.request(req, Some(&link), &mut startup).await?;
    reply.await??;
    let mut sent = [0; 16];
    let size = peer.recv(&mut sent)?;
    assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0]);
    assert_eq!(shown_error(&mut app), "Could not send command");

    app.handle_frame(&link, &mut sent[..size], &mut startup)
        .await?;
    let size = peer.recv(&mut sent)?;
    assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x1a, 6, 0, 0, 0]);
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn a_failed_mode_restore_is_retried_on_the_same_connection() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    let model = plasmapods::Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.state.demo = false;
    app.prefs.remember_control(pair.preference_key(), "mode", 2);
    app.apply_preferences();
    let transparency = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];

    let (link, peer) = Link::local(device.clone())?;
    drop(peer);
    let mut startup = Startup::default();
    app.state.session.report(&transparency).unwrap();
    app.schedule_restore(&mut startup);
    app.restore_listening(&mut startup, Some(&link)).await;
    assert_eq!(app.state.session.pending_mode(), None);
    assert_eq!(
        shown_error(&mut app),
        "Could not restore listening settings"
    );
    // The next report on this link schedules another try.
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());

    // The control channel fails too, but Bluetooth stays connected.
    app.reset("ready");
    app.state.session.device.model = Some(model);
    let (link, peer) = Link::local(device)?;
    let mut startup = Startup::default();
    app.state.session.report(&transparency).unwrap();
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());
    app.restore_listening(&mut startup, Some(&link)).await;
    let mut sent = [0; 16];
    let size = peer.recv(&mut sent)?;
    assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x0d, 2, 0, 0, 0]);
    // A delivered restore is not repeated.
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_none());
    assert!(app.pair_restore().mode_done);
    Ok(())
}

// One AACP session on the same Bluetooth connection, up to its settling interval.
async fn restore_over(app: &mut App<'_>, link: &Link) {
    app.reset("ready");
    app.state.session.device.model = plasmapods::Model::lookup("A3048");
    let transparency = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];
    app.state.session.report(&transparency).unwrap();
    let mut startup = Startup::default();
    app.replay_saved(Some(link), &mut startup).await;
    app.restore_listening(&mut startup, Some(link)).await;
}

#[tokio::test]
async fn a_live_battery_report_spends_its_notice() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
    app.preference("alerts", 1)?;
    app.state.demo = false;
    let (link, _peer) = Link::local(device)?;
    let mut low = [4, 0, 4, 0, 4, 0, 1, 2, 1, 20, 2, 0];
    app.handle_frame(&link, &mut low, &mut Startup::default())
        .await?;
    assert_eq!(app.low_charge(&low), None);
    app.pair_restore().alerts = Default::default();
    assert_eq!(app.low_charge(&low), Some(20));
    Ok(())
}

#[tokio::test]
async fn an_aacp_retry_keeps_the_warning_of_a_failed_restore() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    for (key, warning) in [
        ("level", "Could not send command"),
        ("microphone", "Could not send command"),
        ("mode", "Could not restore listening settings"),
    ] {
        let mut app = app(&bus);
        let model = plasmapods::Model::lookup("A3048").unwrap();
        let pair = ready_pair(&mut app, model).preference_key();
        app.state.demo = false;
        if key == "microphone" {
            app.prefs.set_microphone_side(pair, 2);
        } else {
            app.prefs.remember_control(pair, key, 2);
        }
        let (link, peer) = Link::local(device.clone())?;
        peer.shutdown(std::net::Shutdown::Both)?;
        restore_over(&mut app, &link).await;
        assert_eq!(shown_error(&mut app), warning, "{key}");
        // Only the control channel closes. Bluetooth stays connected.
        for status in ["unavailable", "sync"] {
            app.reset(status);
            assert_eq!(shown_error(&mut app), warning, "{key} {status}");
        }
        let (link, _peer) = Link::local(device.clone())?;
        restore_over(&mut app, &link).await;
        assert_eq!(shown_error(&mut app), "", "{key}");
    }
    Ok(())
}

#[tokio::test]
async fn retrying_the_microphone_side_preserves_an_applied_profile() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    let model = plasmapods::Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.state.demo = false;
    app.prefs.set_microphone_side(pair.preference_key(), 1);
    app.prefs
        .remember_control(pair.preference_key(), "level", 0);
    app.apply_preferences();
    let frame = |key, value| [4, 0, 4, 0, 9, 0, key, value, 0, 0, 0];
    let session = &mut app.state.session;
    session.report(&frame(0x0d, 4)).unwrap();
    session.report(&frame(0x2e, 80)).unwrap();
    app.state.profiles.save(1, session)?;
    session.report(&frame(0x2e, 0)).unwrap();

    // The saved level already matches. Only the microphone side times out.
    let (link, peer) = Link::local(device.clone())?;
    while let Ok(sent) = timeout(Duration::from_millis(20), link.send(&[0])).await {
        sent?;
    }
    let mut startup = Startup::default();
    app.replay_saved(Some(&link), &mut startup).await;
    assert_eq!(shown_error(&mut app), "Could not send command");
    let mut sent = [0; 16];
    while peer.recv(&mut sent).is_ok() {}

    let (mut apply, reply) = request("profileApply", 1);
    apply.target = Some(pair.id);
    app.request(apply, Some(&link), &mut startup).await?;
    reply.await??;
    let size = peer.recv(&mut sent)?;
    assert_eq!(sent[..size], frame(0x2e, 80));
    app.handle_frame(&link, &mut sent[..size], &mut startup)
        .await?;

    assert!(app.pair_restore().waiting.is_empty());
    assert_eq!(app.state.saved_controls["level"], 0);
    // A new control channel on the same Bluetooth connection should retry only the side.
    app.reset("ready");
    app.state.session.device.model = Some(model);
    let (link, peer) = Link::local(device)?;
    app.replay_saved(Some(&link), &mut Startup::default()).await;
    let size = peer.recv(&mut sent)?;
    assert_eq!(sent[..size], frame(0x01, 1));
    assert!(
        peer.recv(&mut sent).is_err(),
        "unexpected second write: {sent:?}"
    );
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn waiting_controls_survive_frames_received_before_the_model() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
    app.state.demo = false;
    app.prefs
        .remember_control(pair.preference_key(), "press", 1);
    app.apply_preferences();
    let (link, peer) = Link::local(device.clone())?;
    drop(peer);
    app.replay_saved(Some(&link), &mut Startup::default()).await;
    assert_eq!(shown_error(&mut app), "Could not send command");

    // The next AACP session reports a Reading before it identifies the model.
    app.reset("ready");
    let (link, peer) = Link::local(device)?;
    let mut startup = Startup::default();
    let mut mode = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];
    app.handle_frame(&link, &mut mode, &mut startup).await?;
    let mut sent = [0; 16];
    assert!(peer.recv(&mut sent).is_err());
    let mut info = [
        &[4, 0, 4, 0, 0x1d, 0, 2, 0xd5, 0, 4, 0],
        &b"Demo\0A3048\0Test\0"[..],
    ]
    .concat();
    app.handle_frame(&link, &mut info, &mut startup).await?;
    let size = peer.recv(&mut sent)?;
    assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x17, 1, 0, 0, 0]);
    assert!(app.pair_restore().waiting.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_partly_applied_profile_clears_the_warning_it_resolved() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
    app.state.demo = false;
    let report = |key, value| [4, 0, 4, 0, 9, 0, key, value, 0, 0, 0];
    app.prefs
        .remember_control(pair.preference_key(), "level", 0);
    app.apply_preferences();
    let session = &mut app.state.session;
    session.report(&report(0x0d, 2)).unwrap();
    session.report(&report(0x2e, 80)).unwrap();
    app.state.profiles.save(1, session)?;
    session.report(&report(0x0d, 3)).unwrap();
    session.report(&report(0x2e, 50)).unwrap();
    app.pair_restore().replayed = true;
    app.pair_restore().waiting = [("level".into(), 0)].into();
    app.pair_restore().failed.insert("level".into());
    assert_eq!(shown_error(&mut app), "Could not send command");

    // Leave room in the socket for one frame, so the second write times out.
    let (full, _peer) = Link::local(device.clone())?;
    let mut room = 0;
    while timeout(Duration::from_millis(20), full.send(&[0]))
        .await
        .is_ok()
    {
        room += 1;
    }
    let (link, _peer) = Link::local(device)?;
    for _ in 1..room {
        link.send(&[0]).await?;
    }
    let (mut apply, mut reply) = request("profileApply", 1);
    apply.target = Some(pair.id);
    app.request(apply, Some(&link), &mut Startup::default())
        .await?;
    assert_eq!(
        reply.try_recv()?.unwrap_err().to_string(),
        "Could not send command"
    );
    assert!(app.pair_restore().waiting.is_empty());
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn a_new_request_for_proximity_keys_clears_the_failed_one() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
    app.prefs
        .update(Some(pair.preference_key()), "proximity", 1)?;
    app.apply_preferences();
    app.pair_restore().keys_failed = true;
    // The keys are still missing after the control channel closes.
    for status in ["unavailable", "ready"] {
        app.reset(status);
        assert_eq!(shown_error(&mut app), "Could not request proximity keys");
    }
    app.state.session.device.model = Some(plasmapods::Model::lookup("A3048").unwrap());
    let (link, _peer) = Link::local(device)?;
    let (mut enable, mut reply) = request("proximity", 1);
    enable.target = Some(pair.id);
    app.request(enable, Some(&link), &mut Startup::default())
        .await?;
    reply.try_recv()??;
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}
