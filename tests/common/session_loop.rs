//! The real session loop, from BlueZ to the published state.
//!
//! BlueZ runs on a private bus, the AirPods hold the other end of a local socket
//! and `pactl` is a script. Every other test calls one step of the loop. These
//! tests check how `live`, `connected` and `run_link` combine them.
use super::{
    super::{
        lifecycle::{app, pulse, request},
        *,
    },
    restore_sequences::{SETTINGS, identity, reading, wire_value},
    tests::{Device, PATH, isolated_bluez},
    *,
};
use serde_json::{Value, json};
use std::fs;
use tokio::{net::UnixDatagram, sync::oneshot};
use zbus::{fdo::ObjectManager, object_server::SignalEmitter};

mod automatic_hd;
mod missing_card;
mod resume_retry;

const ADDRESS: &str = "00:11:22:33:44:55";
const HEADSET: &str = "/org/bluez/hci0/dev_00_11_22_33_44_55";
const OTHER: &str = "/org/bluez/hci0/dev_00_11_22_33_44_66";
/// Generous, because only a failure waits this long.
const LIMIT: Duration = Duration::from_secs(20);

struct Adapter {
    responds: bool,
}

#[zbus::interface(name = "org.bluez.Adapter1")]
impl Adapter {
    #[zbus(property)]
    async fn powered(&self) -> bool {
        if !self.responds {
            // Longer than the service waits. Then a test can make the adapter answer again.
            tokio::time::sleep(Duration::from_secs(6)).await;
        }
        true
    }
}

struct Headset {
    alias: &'static str,
    connected: bool,
}

const OFFLINE: Headset = Headset {
    alias: "Other",
    connected: false,
};

#[zbus::interface(name = "org.bluez.Device1")]
impl Headset {
    async fn connect(
        &mut self,
        #[zbus(signal_emitter)] signals: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        if self.connected {
            return missing_card::requested(self.alias);
        }
        self.connected = true;
        Ok(self.connected_changed(&signals).await?)
    }

    async fn disconnect(&mut self, #[zbus(signal_emitter)] signals: SignalEmitter<'_>) {
        self.connected = false;
        self.connected_changed(&signals).await.unwrap();
    }

    #[zbus(property)]
    fn alias(&self) -> &str {
        self.alias
    }

    #[zbus(property)]
    fn paired(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.connected
    }

    #[zbus(property, name = "UUIDs")]
    fn uuids(&self) -> Vec<&str> {
        vec!["74ec2172-0bad-4d01-8f77-997b2be0722a"]
    }
}

/// The AirPods' end of one AACP session.
struct AirPods(UnixDatagram);

impl AirPods {
    async fn frame(&self) -> Result<Vec<u8>> {
        let mut frame = [0; 64];
        let size = timeout(LIMIT, self.0.recv(&mut frame)).await??;
        Ok(frame[..size].to_vec())
    }

    async fn expect_opcodes(&self, opcodes: &[u8]) -> Result<()> {
        for opcode in opcodes {
            assert_eq!(self.frame().await?[4], *opcode);
        }
        Ok(())
    }

    /// The next setting the AirPods are told to change.
    async fn written(&self) -> Result<(&'static str, u8)> {
        loop {
            if let [4, 0, 4, 0, 9, 0, code, byte, ..] = self.frame().await?[..] {
                let (key, ..) = SETTINGS.iter().find(|setting| setting.1 == code).unwrap();
                return Ok((key, wire_value(key, byte)));
            }
        }
    }

    async fn report(&self, frame: &[u8]) -> Result<()> {
        self.0.send(frame).await?;
        Ok(())
    }

    /// Every later write to this session fails. The AirPods can still report.
    fn refuse_writes(&self) -> Result<()> {
        Ok(self.0.shutdown(std::net::Shutdown::Read)?)
    }
}

struct Desktop {
    bluez: Connection,
    links: tokio::sync::mpsc::UnboundedReceiver<std::os::unix::net::UnixDatagram>,
    actions: tokio::sync::mpsc::Sender<Request>,
    state: tokio::sync::watch::Receiver<super::super::Published>,
}

impl Desktop {
    /// Wait for BlueZ to report the headset and for the service to open AACP.
    async fn airpods(&mut self) -> Result<AirPods> {
        let peer = timeout(LIMIT, self.links.recv()).await?.unwrap();
        let airpods = AirPods(UnixDatagram::from_std(peer)?);
        airpods.expect_opcodes(&[1, 0x4d, 0x0f, 0x29]).await?;
        Ok(airpods)
    }

    async fn bluetooth(&self, connected: bool) -> Result<()> {
        let headset = self
            .bluez
            .object_server()
            .interface::<_, Headset>(HEADSET)
            .await?;
        let mut device = headset.get_mut().await;
        device.connected = connected;
        device.connected_changed(headset.signal_emitter()).await?;
        Ok(())
    }

    /// Wait until the published state holds `value` at `pointer`.
    async fn shows(&mut self, pointer: &str, value: Value) -> Result<()> {
        let matches = |published: &super::super::Published| {
            serde_json::from_str(&published.json)
                .is_ok_and(|state: Value| state.pointer(pointer) == Some(&value))
        };
        let shown = timeout(LIMIT, self.state.wait_for(matches)).await.is_ok();
        assert!(
            shown,
            "{pointer} is not {value}: {}",
            self.state.borrow().json
        );
        Ok(())
    }

    /// Queue a request without letting the session run.
    fn queue(&self, key: &str, value: u8) -> oneshot::Receiver<Result<u64>> {
        let (mut req, reply) = request(key, value);
        req.target.clone_from(&self.state.borrow().current);
        assert!(self.actions.try_send(req).is_ok());
        reply
    }

    async fn set(&self, key: &str, value: u8) -> Result<()> {
        timeout(LIMIT, self.queue(key, value)).await???;
        Ok(())
    }
}

/// Run the service with one connected pair while `script` plays the user and the AirPods.
async fn run(
    prepare: impl FnOnce(&mut crate::preferences::Preferences),
    script: impl AsyncFnOnce(&mut Desktop) -> Result<()>,
) -> Result<()> {
    let Some((bluez, _)) = isolated_bluez().await? else {
        return Ok(());
    };
    pulse::install(&std::env::current_dir()?)?;
    fs::write("volume", "32768\n")?;
    let server = bluez.object_server();
    server.remove::<Device, _>(PATH).await?;
    server
        .at("/org/bluez/hci0", Adapter { responds: true })
        .await?;
    let headset = Headset {
        alias: "Mine",
        connected: true,
    };
    server.at(HEADSET, headset).await?;
    server.at("/", ObjectManager).await?;

    let (peers, links) = tokio::sync::mpsc::unbounded_channel();
    bluetooth::tests::AIRPODS.set(peers).unwrap();
    let bus = Connection::system().await?;
    let mut app = app(&bus);
    app.state.demo = false;
    for key in ["pause", "popup"] {
        app.prefs.update(Some(ADDRESS.into()), key, 0)?;
    }
    prepare(&mut app.prefs);
    let (actions, rx) = tokio::sync::mpsc::channel(4);
    app.rx = rx.into();
    let mut desktop = Desktop {
        bluez,
        links,
        actions,
        state: app.tx.subscribe(),
    };
    tokio::select! {
        result = Box::pin(app.live()) => panic!("the session loop ended: {result:?}"),
        result = script(&mut desktop) => result,
    }
}

/// A paused clock skips to the next timer when Tokio is idle, unless a blocking task is running.
/// This one runs until the returned sender is dropped.
fn stop_skipping() -> std::sync::mpsc::Sender<()> {
    let (release, held) = std::sync::mpsc::channel();
    tokio::task::spawn_blocking(move || held.recv_timeout(LIMIT));
    release
}

#[tokio::test]
async fn every_bluetooth_connection_restores_the_saved_choices() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        for (key, value) in [("level", 0), ("mode", 2), ("one", 1)] {
            prefs.remember_control(ADDRESS.into(), key, value);
        }
    };
    run(saved, async |desktop| {
        let airpods = desktop.airpods().await?;
        desktop.shows("/status", json!("sync")).await?;
        // AirPods that answer the handshake late are subscribed again.
        airpods.report(&[1, 0, 4, 0, 0, 0]).await?;
        airpods.expect_opcodes(&[0x4d, 0x0f, 0x29]).await?;
        airpods.report(&identity()).await?;
        assert_eq!(airpods.written().await?, ("level", 0));
        airpods.report(&reading("level", 0)).await?;
        // The one-AirPod setting first waits a moment for its Reading.
        assert_eq!(airpods.written().await?, ("one", 1));
        // Without a Reading the session asks for one. It never repeats the write.
        airpods.expect_opcodes(&[0x0f]).await?;
        airpods.report(&reading("one", 1)).await?;
        let held = stop_skipping();
        tokio::time::pause();
        airpods.report(&reading("mode", 3)).await?;
        desktop.shows("/device/settings/mode", json!(3)).await?;
        desktop.shows("/status", json!("ready")).await?;

        // The mode waits a second for more Readings, and another request does not hurry it.
        drop(held);
        tokio::time::sleep(Duration::from_millis(900)).await;
        let held = stop_skipping();
        desktop.set("remember.press", 1).await?;
        assert_eq!(airpods.written().await?, ("press", 1));
        tokio::time::resume();
        drop(held);
        assert_eq!(airpods.written().await?, ("mode", 2));
        airpods.report(&reading("press", 1)).await?;
        airpods.report(&reading("mode", 2)).await?;
        desktop.shows("/device/settings/mode", json!(2)).await?;
        desktop.shows("/device/pendingEdits", json!({})).await?;

        desktop.bluetooth(false).await?;
        desktop.shows("/status", json!("offline")).await?;
        desktop.shows("/device/settings", json!({})).await?;
        desktop.bluetooth(true).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        assert_eq!(airpods.written().await?, ("level", 0));
        assert_eq!(airpods.written().await?, ("press", 1));
        assert_eq!(airpods.written().await?, ("one", 1));
        airpods.report(&reading("mode", 3)).await?;
        assert_eq!(airpods.written().await?, ("mode", 2));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_mode_chosen_while_a_restore_is_scheduled_replaces_it() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs.remember_control(ADDRESS.into(), "mode", 2);
    };
    run(saved, async |desktop| {
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        desktop.shows("/status", json!("ready")).await?;
        // Hold the clock, so that a slow computer cannot reach the restore first.
        let held = stop_skipping();
        tokio::time::pause();
        airpods.report(&reading("mode", 3)).await?;
        desktop.shows("/device/settings/mode", json!(3)).await?;
        desktop.set("mode", 4).await?;
        tokio::time::resume();
        drop(held);
        assert_eq!(airpods.written().await?, ("mode", 4));
        airpods.report(&reading("mode", 4)).await?;
        desktop.set("remember.press", 1).await?;
        assert_eq!(airpods.written().await?, ("press", 1));
        // This takes four seconds and the restore was due within one.
        desktop
            .shows("/device/pendingEdits/press/state", json!("unconfirmed"))
            .await?;
        desktop.set("remember.press", 2).await?;
        assert_eq!(airpods.written().await?, ("press", 2));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_request_queued_behind_a_disconnect_is_rejected() -> Result<()> {
    run(
        |_| {},
        async |desktop| {
            let airpods = desktop.airpods().await?;
            airpods.report(&identity()).await?;
            desktop.shows("/status", json!("ready")).await?;
            let disconnect = desktop.queue("disconnect", 1);
            let queued = desktop.queue("remember.press", 1);
            timeout(LIMIT, disconnect).await???;
            let error = timeout(LIMIT, queued).await??.unwrap_err();
            assert_eq!(error.to_string(), "AirPods disconnected");
            desktop.shows("/status", json!("offline")).await?;
            // The choice was never written.
            assert!(airpods.0.try_recv(&mut [0; 64]).is_err());
            Ok(())
        },
    )
    .await
}

#[tokio::test]
async fn a_disconnect_ends_the_session_while_bluez_cannot_list_devices() -> Result<()> {
    run(
        |_| {},
        async |desktop| {
            let airpods = desktop.airpods().await?;
            airpods.report(&identity()).await?;
            desktop.shows("/status", json!("ready")).await?;
            let server = desktop.bluez.object_server();
            let adapter = server.interface::<_, Adapter>("/org/bluez/hci0").await?;
            adapter.get_mut().await.responds = false;
            desktop.bluetooth(false).await?;
            desktop.shows("/status", json!("starting")).await?;
            Ok(())
        },
    )
    .await
}

#[tokio::test]
async fn an_aacp_retry_leaves_later_changes_alone() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs.remember_control(ADDRESS.into(), "level", 0);
    };
    run(saved, async |desktop| {
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        assert_eq!(airpods.written().await?, ("level", 0));
        // Only the control channel closes. The session reads that as an empty packet.
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        // The session opens another channel by itself.
        let airpods = desktop.airpods().await?;
        airpods.report(&reading("level", 80)).await?;
        airpods.report(&identity()).await?;
        // The level alone makes the session ready. Controls also need the model.
        desktop
            .shows("/device/model/number", json!("A3063"))
            .await?;
        desktop.shows("/device/settings/level", json!(80)).await?;
        desktop.set("remember.press", 1).await?;
        assert_eq!(airpods.written().await?, ("press", 1));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_failed_restore_keeps_its_warning_until_the_choice_is_sent() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        for (key, value) in [("allowOff", 1), ("cycle", 7)] {
            prefs.remember_control(ADDRESS.into(), key, value);
        }
    };
    run(saved, async |desktop| {
        let failed = json!("Could not send command");
        let airpods = desktop.airpods().await?;
        airpods.report(&reading("allowOff", 1)).await?;
        airpods.refuse_writes()?;
        airpods.report(&identity()).await?;
        desktop.shows("/error", failed.clone()).await?;

        // Without Off the cycle cannot be sent, but it is still waiting.
        airpods.report(&reading("allowOff", 0)).await?;
        desktop.shows("/device/settings/allowOff", json!(0)).await?;
        desktop.shows("/error", failed.clone()).await?;

        // Only the control channel closes, so the choice waits for the next one.
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        desktop.shows("/error", failed.clone()).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&reading("allowOff", 0)).await?;
        airpods.report(&identity()).await?;
        desktop
            .shows("/device/model/number", json!("A3063"))
            .await?;
        desktop.shows("/error", failed).await?;
        airpods.report(&reading("allowOff", 1)).await?;
        assert_eq!(airpods.written().await?, ("cycle", 7));
        desktop.shows("/error", json!("")).await?;
        Ok(())
    })
    .await
}

#[tokio::test]
async fn leaving_a_pair_between_control_channels_replies_with_the_result() -> Result<()> {
    const OTHER_ADDRESS: &str = "00:11:22:33:44:66";
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs
            .update(Some(OTHER_ADDRESS.into()), "popup", 0)
            .unwrap();
        for address in [ADDRESS, OTHER_ADDRESS] {
            prefs.remember_control(address.into(), "level", 0);
        }
    };
    run(saved, async |desktop| {
        desktop.bluez.object_server().at(OTHER, OFFLINE).await?;
        for (key, name) in [("select", "Mine"), ("disconnect", "Other")] {
            let airpods = desktop.airpods().await?;
            desktop.shows("/name", json!(name)).await?;
            airpods.refuse_writes()?;
            airpods.report(&identity()).await?;
            desktop
                .shows("/error", json!("Could not send command"))
                .await?;
            airpods.report(&[]).await?;
            desktop.shows("/status", json!("unavailable")).await?;

            let state: Value = serde_json::from_str(&desktop.state.borrow().json)?;
            let pairs = state["pairs"].as_array().unwrap();
            let next = pairs.iter().find(|pair| pair["name"] == "Other").unwrap();
            let (mut req, reply) = request(key, 1);
            req.target = state["current"].as_str().map(str::to_owned);
            req.text = next["id"].as_str().map(str::to_owned);
            assert!(desktop.actions.try_send(req).is_ok());
            let revision = timeout(LIMIT, reply).await???;
            let state: Value = serde_json::from_str(&desktop.state.borrow().json)?;
            assert_eq!(state["revision"], revision);
            assert_eq!(state["error"], "", "{key}");
            assert_ne!(state["status"], "unavailable", "{key}");
        }
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_live_session_follows_the_catalog_and_the_audio_monitor() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs.remember_hd(ADDRESS.into(), Some(crate::microphone::Mode::Plain));
    };
    run(saved, async |desktop| {
        let airpods = desktop.airpods().await?;
        airpods.report(&[4, 0, 4, 0, 6, 0, 1, 1]).await?;
        airpods.report(&identity()).await?;
        desktop.shows("/volume", json!(50)).await?;
        // The saved HD microphone waits for a worn AirPod. This bus has no
        // logind, so recording fails before it reaches PipeWire.
        desktop.shows("/hdMic", json!("off")).await?;
        airpods.report(&[4, 0, 4, 0, 6, 0, 0, 0]).await?;
        desktop.shows("/hdMic", json!("failed")).await?;

        fs::write("stop", "")?;
        desktop.shows("/volume", Value::Null).await?;
        desktop.shows("/hdMic", Value::Null).await?;
        desktop.set("remember.press", 1).await?;
        assert_eq!(airpods.written().await?, ("press", 1));

        let server = desktop.bluez.object_server().clone();
        server.at(OTHER, OFFLINE).await?;
        desktop.shows("/pairs/1/name", json!("Other")).await?;
        desktop.shows("/status", json!("ready")).await?;

        // The user removes the active pair in Bluetooth settings.
        server.remove::<Headset, _>(HEADSET).await?;
        desktop.shows("/pairs/0/name", json!("Other")).await?;
        desktop.shows("/status", json!("offline")).await?;
        desktop.shows("/device/settings", json!({})).await?;
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_mode_confirmed_by_the_next_control_channel_is_saved() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs.remember_control(ADDRESS.into(), "mode", 3);
    };
    run(saved, async |desktop| {
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        airpods.report(&reading("mode", 3)).await?;
        desktop.shows("/device/settings/mode", json!(3)).await?;

        // The channel closes before the AirPods confirm the choice.
        desktop.set("remember.mode", 2).await?;
        assert_eq!(airpods.written().await?, ("mode", 2));
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        airpods.report(&reading("mode", 2)).await?;
        desktop.shows("/savedControls/mode", json!(2)).await?;

        // Refresh controls while the mode and another choice are unconfirmed.
        desktop.set("remember.mode", 4).await?;
        assert_eq!(airpods.written().await?, ("mode", 4));
        desktop.set("remember.press", 1).await?;
        assert_eq!(airpods.written().await?, ("press", 1));
        desktop.shows("/canRefresh", json!(true)).await?;
        desktop.set("refreshOne", 1).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        airpods.report(&reading("mode", 4)).await?;
        desktop.shows("/savedControls/mode", json!(4)).await?;

        // A choice that never reached the AirPods is not saved.
        desktop.set("remember.mode", 2).await?;
        assert_eq!(airpods.written().await?, ("mode", 2));
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        for mode in [4, 2] {
            airpods.report(&reading("mode", mode)).await?;
            desktop.shows("/device/settings/mode", json!(mode)).await?;
            desktop.shows("/savedControls/mode", json!(4)).await?;
        }
        Ok(())
    })
    .await
}

#[tokio::test]
async fn repeating_an_unsaved_hd_opt_out_saves_it() -> Result<()> {
    use crate::{microphone::Mode, preferences::Preferences};
    const FILE: &str = "plasmapods/preferences.json";
    let saved = |prefs: &mut Preferences| {
        prefs.remember_hd(ADDRESS.into(), Some(Mode::Stereo));
        prefs.save().unwrap();
    };
    run(saved, async |desktop| {
        desktop.airpods().await?.report(&identity()).await?;
        desktop.shows("/rememberedHD", json!("stereo")).await?;
        desktop.shows("/status", json!("ready")).await?;

        // Block the write. The opt-out holds, but no repeat may report success.
        fs::rename(FILE, "backup")?;
        fs::create_dir(FILE)?;
        for _ in 0..2 {
            let error = desktop.set("hdMic", 0).await.unwrap_err();
            assert_eq!(error.to_string(), "Could not save settings");
            desktop.shows("/rememberedHD", json!(null)).await?;
        }
        fs::remove_dir(FILE)?;
        fs::rename("backup", FILE)?;

        // A restart reads the file, and must not turn HD back on.
        let load = || Preferences::load().get(Some(ADDRESS));
        assert!(load().remembered_hd.is_some());
        desktop.set("hdMic", 0).await?;
        assert!(load().remembered_hd.is_none());
        // A lost or unreadable file would also load without HD, but with the popup on.
        assert!(!load().popup);
        Ok(())
    })
    .await
}

#[tokio::test]
async fn selecting_a_pair_that_left_unnoticed_starts_a_new_connection() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs.remember_control(ADDRESS.into(), "mode", 3);
        prefs
            .update(Some("00:11:22:33:44:66".into()), "popup", 0)
            .unwrap();
    };
    run(saved, async |desktop| {
        let other = Headset {
            alias: "Other",
            connected: true,
        };
        desktop.bluez.object_server().at(OTHER, other).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        airpods.report(&reading("mode", 3)).await?;
        desktop.shows("/pairs/1/connected", json!(true)).await?;
        desktop.shows("/device/settings/mode", json!(3)).await?;
        desktop.set("remember.mode", 2).await?;
        assert_eq!(airpods.written().await?, ("mode", 2));
        let state: Value = serde_json::from_str(&desktop.state.borrow().json)?;
        let select = |desktop: &Desktop, index: usize| {
            let (mut req, reply) = request("select", 0);
            req.target.clone_from(&desktop.state.borrow().current);
            req.text = state["pairs"][index]["id"].as_str().map(str::to_owned);
            assert!(desktop.actions.try_send(req).is_ok());
            reply
        };
        timeout(LIMIT, select(desktop, 1)).await???;
        desktop.airpods().await?;
        desktop.shows("/name", json!("Other")).await?;
        // The pair leaves while the service talks to the other one. No signal
        // reports it.
        let server = desktop.bluez.object_server();
        let mine = server.interface::<_, Headset>(HEADSET).await?;
        mine.get_mut().await.connected = false;
        timeout(LIMIT, select(desktop, 0)).await???;
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        airpods.report(&reading("mode", 2)).await?;
        assert_eq!(airpods.written().await?, ("mode", 3));
        Ok(())
    })
    .await
}
