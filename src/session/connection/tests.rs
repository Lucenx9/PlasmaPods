mod restore;

pub(super) use super::link_retry::tests::{Device, PATH};
use super::*;
use crate::session::lifecycle::{app, private_bus, private_bus_address, request};
use std::sync::Arc;
use tokio::sync::Barrier;

// bluer reads the system bus address from the environment, so isolate these tests.
pub(crate) async fn isolated_bluez() -> Result<Option<(Connection, bluer::Session)>> {
    if let Ok(address) = std::env::var("PLASMAPODS_TEST_BLUEZ_BUS") {
        assert_eq!(std::env::var("DBUS_SYSTEM_BUS_ADDRESS")?, address);
        let bus = zbus::connection::Builder::address(address.as_str())
            .name("org.bluez")
            .serve_at(PATH, Device::Connected)
            .build()
            .await?;
        return Ok(Some((bus, bluer::Session::new().await?)));
    }
    let (_daemon, address) = private_bus_address().await;
    // These sessions are not simulated, so they save the choices they receive.
    let settings = tempfile::tempdir()?;
    let mut child = tokio::process::Command::new(std::env::current_exe()?);
    if std::env::args().any(|arg| arg == "--nocapture") {
        child.arg("--nocapture");
    }
    let status = child
        .arg("--include-ignored")
        .arg("--exact")
        .arg(std::thread::current().name().unwrap())
        .env("PLASMAPODS_TEST_BLUEZ_BUS", &address)
        .env("DBUS_SYSTEM_BUS_ADDRESS", &address)
        .env("XDG_CONFIG_HOME", settings.path())
        .env("XDG_STATE_HOME", settings.path())
        // Nothing here may reach the desktop's players, audio server or notifications.
        .env("DBUS_SESSION_BUS_ADDRESS", &address)
        .env("PATH", settings.path())
        .current_dir(settings.path())
        .status()
        .await?;
    assert!(status.success());
    Ok(None)
}

#[tokio::test]
async fn disconnect_works_while_controls_are_unavailable() {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
    app.state.current = Some(pair.id.clone());
    app.state.pairs = vec![pair.clone()];
    // A simulated pair has no BlueZ device, so an accepted command stops there.
    for (status, error) in [
        ("sync", "Device unavailable"),
        ("unavailable", "Device unavailable"),
        ("offline", "AirPods disconnected"),
    ] {
        app.reset(status);
        let (mut req, _reply) = request("disconnect", 1);
        req.target = Some(pair.id.clone());
        let result = app.idle_request(&req).await.unwrap_err();
        assert_eq!(result.to_string(), error, "{status}");
    }
}

#[tokio::test]
async fn disconnect_timeout_has_a_translatable_error() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let mut app = app(&bus);
    let error = app.disconnect(&device).await.unwrap_err();
    assert_eq!(error.to_string(), "Disconnection timed out");
    // BlueZ can still finish the request, so auto-connect must stay held.
    assert!(app.nearby.inhibited.contains(&device.address()));
    assert!(app.pair_restore().audio_done);
    Ok(())
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum BluezError {
    InProgress(String),
    Failed(String),
}

// BlueZ refuses Connect while another attempt runs: auto-connect, the user or the
// Plasma applet. That attempt ends after two refusals.
struct Busy {
    attempts: u8,
    connects: bool,
    fails: bool,
    gate: Option<Arc<Barrier>>,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl Busy {
    async fn connect(&mut self) -> Result<(), BluezError> {
        if let Some(gate) = self.gate.take() {
            gate.wait().await;
            gate.wait().await;
        }
        self.attempts += 1;
        match self.attempts {
            1..=2 => Err(BluezError::InProgress("br-connection-busy".into())),
            _ if self.fails => Err(BluezError::Failed("br-connection-page-timeout".into())),
            _ => Ok(()),
        }
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.connects && self.attempts >= 2
    }

    #[zbus(property)]
    fn paired(&self) -> bool {
        true
    }

    #[zbus(property, name = "UUIDs")]
    fn uuids(&self) -> Vec<&str> {
        vec!["74ec2172-0bad-4d01-8f77-997b2be0722a"]
    }
}

#[tokio::test]
async fn only_an_explicit_connect_waits_for_an_attempt_in_progress() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let mut pair = Pair::simulated(1, plasmapods::Model::lookup("A3048").unwrap());
    for (id, wait, connects, fails, attempts) in [
        (2, true, true, false, 2),
        (3, true, false, false, 3),
        (4, true, false, true, 3),
        // Auto-connect must not undo a connection that the user cancels.
        (5, false, false, false, 1),
    ] {
        let address = bluer::Address([id; 6]);
        let path = PATH.replace("01", &format!("{id:02}"));
        let device = Busy {
            attempts: 0,
            connects,
            fails,
            gate: None,
        };
        bus.object_server().at(path.as_str(), device).await?;
        pair.device = Some(session.adapter("hci0")?.device(address)?);
        let result = pair.connect(wait).await;
        if wait && !fails {
            assert!(result?);
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.to_string(), "Bluetooth connection failed");
        }
        let device = bus.object_server().interface::<_, Busy>(path).await?;
        assert_eq!(device.get().await.attempts, attempts);
    }
    Ok(())
}

async fn delayed_pair(
    bus: &Connection,
    session: &bluer::Session,
    id: u8,
    fails: bool,
) -> Result<(Pair, Arc<Barrier>)> {
    let gate = Arc::new(Barrier::new(2));
    let device = Busy {
        attempts: 2,
        connects: false,
        fails,
        gate: Some(gate.clone()),
    };
    let path = PATH.replace("01", &format!("{id:02}"));
    bus.object_server().at(path.as_str(), device).await?;
    let mut pair = Pair::simulated(1, plasmapods::Model::lookup("A3048").unwrap());
    pair.device = Some(session.adapter("hci0")?.device(bluer::Address([id; 6]))?);
    Ok((pair, gate))
}

#[tokio::test]
async fn global_preferences_at_the_front_finish_during_connect() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    for (id, command, fails) in [(2, "connect", true), (3, "select", false)] {
        let mut app = app(&bus);
        let (mut pair, gate) = delayed_pair(&bus, &session, id, fails).await?;
        let (mut req, reply) = request(command, 1);
        let previous = Pair::simulated(0, pair.demo.unwrap());
        let mut pairs = vec![pair.clone()];
        if command == "select" {
            req.text = Some(pair.id.clone());
            pairs.push(previous.clone());
        }
        app.use_pairs(Some(pairs));
        req.target = app.state.current.clone();
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        app.rx = rx;
        let (mut disconnect, mut first) = request("disconnect", 1);
        disconnect.target = req.target.clone();
        let (mut refresh, mut second) = request("refresh", 1);
        refresh.target = Some(pair.id.clone());
        let state = app.tx.subscribe();
        let current = req.target.clone();
        let during_connect = async {
            gate.wait().await;
            let (language, changed) = request("language", 2);
            tx.send(language).await?;
            tx.send(disconnect).await?;
            tx.send(refresh).await?;
            let revision = changed.await??;
            let published: serde_json::Value = serde_json::from_str(&state.borrow().json)?;
            assert_eq!(published["language"], 2);
            assert_eq!(published["revision"], revision);
            assert_eq!(state.borrow().current, current);
            assert!(first.try_recv().is_err() && second.try_recv().is_err());
            gate.wait().await;
            Ok::<_, anyhow::Error>(revision)
        };
        let (_, revision) = timeout(Duration::from_secs(2), async {
            tokio::try_join!(app.idle(req), during_connect)
        })
        .await??;
        let disconnect_error = if fails {
            let error = reply.await?.unwrap_err();
            assert_eq!(error.to_string(), "Bluetooth connection failed");
            assert!(app.preferred.is_none());
            "AirPods disconnected"
        } else {
            assert!(reply.await?? > revision);
            assert_eq!(app.preferred.as_ref(), Some(&pair.id));
            pair.connected = true;
            app.use_pairs(Some(vec![pair, previous]));
            "Device changed"
        };
        assert_eq!(app.state.language, 2);
        drop(tx);
        let mut retry = LinkRetry::default();
        app.wait_for_change(std::future::pending(), &mut retry)
            .await?;
        assert_eq!(first.try_recv()?.unwrap_err().to_string(), disconnect_error);
        app.wait_for_change(std::future::pending(), &mut retry)
            .await?;
        second.try_recv()??;
    }
    Ok(())
}

#[tokio::test]
async fn audio_left_unread_by_a_slow_request_stays_muted() -> Result<()> {
    let Some((_bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let (link, peer) = Link::local(device)?;
    let microphone = crate::microphone::Microphone::default();
    let mute = &microphone.mute;
    let mut frame = [0; 1024];
    let battery = [4, 0, 4, 0, 4, 0, 0];
    peer.send(&battery)?;
    let read = microphone.input().control(&link, &mut frame).await?;
    assert_eq!(read, Some(battery.len()));

    mute.set(true);
    let wait = Duration::from_millis(20);
    let idle = timeout(wait, microphone.input().control(&link, &mut frame)).await;
    assert!(idle.is_err());
    assert_eq!(mute.arriving(), 1);
    // The words arrive while another request keeps the session busy, so tokio has
    // not seen them yet.
    peer.send(&[4, 0, 4, 0, 0x58, 0, 1, 0])?;
    peer.send(&battery)?;
    mute.set(false);
    let read = microphone.input().control(&link, &mut frame).await?;
    assert_eq!(read, Some(battery.len()), "control frames still arrive");
    assert_eq!(mute.arriving(), 1);
    let idle = timeout(wait, microphone.input().control(&link, &mut frame)).await;
    assert!(idle.is_err());
    assert_eq!(mute.arriving(), 2);
    Ok(())
}
