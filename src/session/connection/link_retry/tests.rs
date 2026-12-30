use super::*;
use crate::session::{
    Pair, isolated_bluez,
    lifecycle::{app, claim, private_bus, private_bus_address, request},
};

pub const PATH: &str = "/org/bluez/hci0/dev_01_01_01_01_01_01";
pub const WAIT: Duration = Duration::from_millis(500);

pub enum Device {
    Connected,
    PendingReconnect,
    PendingTimeout,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl Device {
    async fn disconnect(&self) {
        pending::<()>().await
    }

    #[zbus(property)]
    async fn connected(&self, #[zbus(connection)] bus: &Connection) -> bool {
        // BlueZ flushes pending property changes before replying to Get.
        if matches!(self, Self::PendingTimeout) {
            let body = ("org.bluez.Reason.Timeout", "test");
            bus.emit_signal(None::<&str>, PATH, DEVICE, "Disconnected", &body)
                .await
                .unwrap();
            return false;
        }
        if matches!(self, Self::PendingReconnect) {
            reconnect(bus).await.unwrap();
        }
        true
    }
}

pub async fn listen(device: Device) -> Result<(tokio::process::Child, Connection, LinkRetry)> {
    let (daemon, address) = private_bus_address().await;
    let bluez = zbus::connection::Builder::address(address.as_str())
        .name("org.bluez")
        .serve_at(PATH, device)
        .build()
        .await?;
    let subscriber = zbus::connection::Builder::address(address.as_str())
        .build()
        .await?;
    let retry = LinkRetry {
        address: Some(bluer::Address([1; 6])),
        events: Some(device_signals(&subscriber, PATH.into()).await?),
        ..Default::default()
    };
    Ok((daemon, bluez, retry))
}

async fn change(bus: &Connection, interface: &str, key: &str, value: bool) -> Result<()> {
    let properties = HashMap::from([(key, Variant::Bool(value))]);
    let body = (interface, properties, Vec::<&str>::new());
    bus.emit_signal(None::<&str>, PATH, PROPERTIES, "PropertiesChanged", &body)
        .await?;
    Ok(())
}

pub async fn reconnect(bus: &Connection) -> Result<()> {
    change(bus, DEVICE, "Connected", false).await?;
    change(bus, DEVICE, "Connected", true).await
}

#[test]
fn aacp_backoff_follows_one_bluetooth_connection() {
    let first = bluer::Address([1; 6]);
    let second = bluer::Address([2; 6]);
    let mut retry = LinkRetry::default();
    retry.observe(Some(first));
    assert!(retry.deadline.is_none());
    let check_delay = |retry: &mut LinkRetry, ready, millis| {
        let delay = Duration::from_millis(millis);
        let earliest = Instant::now() + delay;
        retry.failed(ready);
        assert!((earliest..=Instant::now() + delay).contains(&retry.deadline.unwrap()));
    };
    for millis in [1500, 3000, 6000, 30000, 30000] {
        check_delay(&mut retry, false, millis);
        let deadline = retry.deadline;
        retry.observe(Some(first));
        assert_eq!(retry.deadline, deadline);
    }
    check_delay(&mut retry, true, 1500);
    for address in [None, Some(first), Some(second)] {
        retry.observe(address);
        assert!(retry.deadline.is_none());
        if address.is_some() {
            check_delay(&mut retry, false, 1500);
        }
    }
}

#[tokio::test]
async fn same_pair_on_another_adapter_uses_the_new_device() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let mut app = app(&bus);
    app.state.demo = false;
    let mut retry = LinkRetry::default();
    let mut pair = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
    for (adapter, fresh) in [("hci0", true), ("hci0", false), ("hci1", true)] {
        if adapter == "hci1" {
            bus.object_server().remove::<Device, _>(PATH).await?;
            bus.object_server()
                .at(PATH.replace("hci0", "hci1"), Device::Connected)
                .await?;
        }
        pair.device = Some(session.adapter(adapter)?.device(bluer::Address([1; 6]))?);
        let device = app
            .select_link(Some(vec![pair.clone()]), &mut retry)
            .await
            .unwrap();
        retry.listen(&bus, &device).await;
        assert!(retry.events.is_some());
        app.sync_restore(&mut retry).await?;
        assert_eq!(claim(&mut app.restore, &pair.id), fresh);
    }

    // A live scan must release the old adapter even if the next scan fails.
    assert!(app.refresh_pairs(Ok(Some(vec![pair.clone()]))));
    pair.device = Some(session.adapter("hci0")?.device(bluer::Address([1; 6]))?);
    assert!(!app.refresh_pairs(Ok(Some(vec![pair.clone()]))));
    app.finish_link(&mut retry);
    assert!(retry.events.is_none());
    assert!(claim(&mut app.restore, &pair.id));
    Ok(())
}

#[tokio::test]
async fn a_timeout_queued_during_the_offline_scan_still_counts() -> Result<()> {
    let (_daemon, _bus, mut retry) = listen(Device::PendingTimeout).await?;
    assert!(retry.confirm_timeout().await);
    Ok(())
}

#[tokio::test]
async fn a_timeout_is_not_confirmed_while_still_connected() -> Result<()> {
    let (_daemon, _bus, mut retry) = listen(Device::Connected).await?;
    retry.timed_out = true;
    assert!(!retry.confirm_timeout().await);
    Ok(())
}

#[tokio::test]
async fn a_timeout_is_not_confirmed_when_connected_cannot_be_read() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
    retry.timed_out = true;
    bus.object_server().remove::<Device, _>(PATH).await?;
    assert!(!retry.confirm_timeout().await);
    Ok(())
}

#[tokio::test]
async fn only_a_timeout_on_the_current_link_allows_recovery() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
    for (reason, reconnect, expected) in [
        ("Timeout", false, true),
        ("Local", false, false),
        ("Remote", false, false),
        ("Unknown", false, false),
        ("Timeout", true, false),
        ("Timeout", false, true),
    ] {
        let body = (format!("org.bluez.Reason.{reason}"), "test");
        bus.emit_signal(None::<&str>, PATH, DEVICE, "Disconnected", &body)
            .await?;
        change(&bus, DEVICE, "Connected", false).await?;
        if reconnect {
            change(&bus, DEVICE, "Connected", true).await?;
        }
        // A later discovery signal fences the preceding messages on this bus.
        change(&bus, DEVICE, "ServicesResolved", true).await?;
        retry.discovered = false;
        while !retry.discovered {
            timeout(WAIT, retry.device_ready()).await?;
        }
        assert_eq!(retry.timed_out, expected, "{reason}, reconnect={reconnect}");
    }
    Ok(())
}

#[tokio::test]
async fn global_preferences_keep_the_catalog_wait_and_retry_deadline() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    tokio::time::pause();
    let mut app = app(&bus);
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    app.rx = rx;
    let mut retry = LinkRetry::default();
    for (status, value) in [("offline", 1), ("unavailable", 0)] {
        app.reset(status);
        if status == "unavailable" {
            retry.failed(false);
            tokio::time::advance(Duration::from_millis(100)).await;
        }
        let deadline = retry.deadline;
        let catalog = tokio::sync::Notify::new();
        let mut wait = Box::pin(app.wait_for_change(catalog.notified(), &mut retry));
        for key in ["language", "indicator", "setup"] {
            let (req, mut reply) = request(key, value);
            tx.try_send(req)?;
            assert!(wait.as_mut().now_or_never().is_none(), "{status}: {key}");
            reply.try_recv()??;
        }
        catalog.notify_one();
        timeout(WAIT, wait).await??;
        assert_eq!(retry.deadline, deadline);
    }
    let (refresh, mut reply) = request("refresh", 1);
    tx.try_send(refresh)?;
    timeout(WAIT, app.wait_for_change(pending(), &mut retry)).await??;
    reply.try_recv()??;
    assert!(retry.deadline.is_none());
    Ok(())
}

#[tokio::test]
async fn retry_follows_device_across_rescan_and_interface_removal() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
    let mut app = app(&bus);
    let (_tx, rx) = tokio::sync::mpsc::channel(1);
    app.rx = rx;
    retry.failed(false);
    app.wait_for_change(async {}, &mut retry).await?;
    assert!(retry.waiting());
    for connected in [false, true] {
        change(&bus, "org.bluez.MediaControl1", "Connected", connected).await?;
    }
    change(&bus, DEVICE, "ServicesResolved", false).await?;
    let quiet = timeout(Duration::from_millis(40), retry.device_ready()).await;
    assert!(quiet.is_err());
    let removed = (
        zbus::ObjectPath::try_from(PATH)?,
        vec!["org.bluez.Battery1"],
    );
    bus.emit_signal(
        None::<&str>,
        "/",
        "org.freedesktop.DBus.ObjectManager",
        "InterfacesRemoved",
        &removed,
    )
    .await?;
    for connected in [false, true] {
        change(&bus, DEVICE, "Connected", connected).await?;
    }
    timeout(WAIT, app.wait_for_change(pending(), &mut retry)).await??;
    assert!(!retry.waiting());
    assert_eq!(retry.failures, 0);
    let due = Instant::now() + Duration::from_millis(10);
    retry.deadline = Some(due);
    app.wait_for_change(pending(), &mut retry).await?;
    assert!(Instant::now() >= due);
    assert!(retry.deadline.is_none());
    Ok(())
}

#[tokio::test]
async fn discovery_during_read_retry_ends_backoff() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
    retry.failed(false);
    change(&bus, DEVICE, "ServicesResolved", true).await?;
    timeout(WAIT, retry.device_ready()).await?;
    assert!(!retry.waiting());
    Ok(())
}

#[tokio::test]
async fn reconnect_during_teardown_outlives_the_ready_session() -> Result<()> {
    let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
    let properties = retry.events.as_ref().unwrap().0.clone();
    let cases = [
        (false, false, false),
        (true, false, true),
        (true, true, false),
    ];
    for (ready, reconnect, wait) in cases {
        let session = async {
            if reconnect {
                change(&bus, DEVICE, "Connected", false).await?;
                change(&bus, DEVICE, "Connected", true).await?;
            }
            change(&bus, DEVICE, "ServicesResolved", true).await?;
            // This reply follows the signals, so none is still on its way here.
            properties
                .call_method("Get", &(DEVICE, "Connected"))
                .await?;
            tokio::time::sleep(Duration::from_millis(40)).await;
            anyhow::bail!("synthetic session failure")
        };
        assert!(retry.attempt::<()>(session).await.is_err());
        retry.failed(ready);
        assert_eq!(retry.waiting(), wait, "ready={ready} reconnect={reconnect}");
    }
    assert_eq!(retry.failures, 0);
    Ok(())
}
