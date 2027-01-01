use super::*;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::oneshot,
};
use zbus::{Connection, connection::Builder};

pub(crate) async fn private_bus_address() -> (tokio::process::Child, String) {
    let mut daemon = Command::new("dbus-daemon")
        .args([
            concat!(
                "--config-file=",
                env!("CARGO_MANIFEST_DIR"),
                "/tests/session.conf"
            ),
            "--nofork",
            "--print-address=1",
        ])
        .kill_on_drop(true)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(daemon.stdout.take().unwrap())
        .read_line(&mut line)
        .await
        .unwrap();
    (daemon, line.trim().to_owned())
}

pub(crate) async fn private_bus() -> (tokio::process::Child, Connection) {
    let (daemon, address) = private_bus_address().await;
    let bus = Builder::address(address.as_str()).build().await.unwrap();
    (daemon, bus)
}

pub(super) fn app(bus: &Connection) -> App<'_> {
    let (tx, _) = watch::channel(Published::default());
    let (_, rx) = mpsc::channel(1);
    App {
        state: State {
            demo: true,
            session: Session::new("starting", false),
            popup: true,
            ..State::default()
        },
        tx,
        rx,
        queued: None,
        bus,
        last_notice: None,
        preferred: None,
        restore: Restore::default(),
        prefs: Preferences::default(),
        nearby: crate::proximity::Service::new(bus),
        playback: Default::default(),
        history: Default::default(),
        conversation: None,
        volume_restore: HashMap::new(),
    }
}

// The panel shows warnings as of the last published state.
pub(super) fn shown_error(app: &mut App<'_>) -> String {
    app.publish().unwrap();
    app.state.session.error.clone()
}

// Marks the saved mode as restored. True if it was still due.
pub(super) fn claim(restore: &mut Restore, id: &str) -> bool {
    !std::mem::replace(&mut restore.pair(Some(id)).mode_done, true)
}

pub(super) fn request(key: &str, value: u8) -> (Request, oneshot::Receiver<Result<u64>>) {
    let (reply, result) = oneshot::channel();
    (
        Request {
            queue_slot: None,
            key: key.into(),
            value,
            target: None,
            text: None,
            reply,
        },
        result,
    )
}

#[tokio::test]
async fn reconnecting_a_second_pair_rearms_only_its_preset() {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let active = Pair::simulated(0, model);
    let mut other = Pair::simulated(1, model);
    app.state.current = Some(active.id.clone());
    claim(&mut app.restore, &active.id);
    claim(&mut app.restore, &other.id);
    assert!(app.refresh_pairs(Ok(Some(vec![active.clone(), other.clone()]))));
    other.connected = true;
    assert!(app.refresh_pairs(Ok(Some(vec![active.clone(), other.clone()]))));
    assert!(!claim(&mut app.restore, &active.id));
    assert!(claim(&mut app.restore, &other.id));
}

#[tokio::test]
async fn owner_replacement_withdraws_live_readings_and_rearms_restore() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    app.state.simulate(Model::lookup("A3048").unwrap());
    claim(&mut app.restore, "demo-0");
    app.publish()?;
    app.bluez_changed().await?;
    assert_eq!(app.state.session.status, "radio");
    assert_eq!(app.tx.borrow().serials, [None, None, None]);
    assert!(claim(&mut app.restore, "demo-0"));
    Ok(())
}

#[tokio::test]
async fn each_pair_keeps_its_own_volume_restore() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let (first, second) = (bluer::Address([1; 6]), bluer::Address([2; 6]));
    app.start_conversation(first);
    app.stop_conversation();
    // Another pair connects before the first one returns.
    app.start_conversation(second);
    app.stop_conversation();
    assert!(app.volume_restore.contains_key(&first));
    app.start_conversation(first);
    assert!(!app.volume_restore.contains_key(&first));
    assert!(app.volume_restore.contains_key(&second));
    app.stop_conversation();
    Ok(())
}

#[tokio::test]
async fn revision_tracks_changes_across_session_resets() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let revision = |app: &App<'_>| -> Result<u64> {
        let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
        state["revision"].as_u64().context("missing revision")
    };
    app.publish()?;
    let initial = revision(&app)?;
    app.publish()?;
    assert_eq!(revision(&app)?, initial);
    app.state.language = 2;
    app.publish()?;
    assert_eq!(revision(&app)?, initial + 1);
    app.state.session.status = "ready";
    app.reset("offline");
    app.publish()?;
    assert_eq!(revision(&app)?, initial + 2);
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["sessionRevision"], initial + 2);
    Ok(())
}

#[tokio::test]
async fn idle_command_publishes_before_reply() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    app.publish()?;
    let (req, reply) = request("language", 2);
    assert!(!app.idle(req).await?);
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["language"], 2);
    // A later publish must not change the revision carried by this reply.
    app.state.language = 1;
    app.publish()?;
    assert_eq!(state["revision"], reply.await??);
    Ok(())
}

#[tokio::test]
async fn only_a_valid_retry_request_shortens_the_wait() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let (mut stale, reply) = request("refresh", 1);
    stale.target = Some("old".into());
    assert!(!app.idle(stale).await?);
    assert!(reply.await?.is_err());
    let (refresh, reply) = request("refresh", 1);
    assert!(app.idle(refresh).await?);
    reply.await??;
    Ok(())
}

#[tokio::test]
async fn successful_disconnect_withdraws_serials_before_reply() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    app.state.simulate(Model::lookup("A3048").unwrap());
    app.publish()?;
    let (req, reply) = request("disconnect", 1);
    app.finish_request(req, Ok(()), true)?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["revision"], reply.await??);
    assert_eq!(app.tx.borrow().serials, [None, None, None]);
    Ok(())
}

#[tokio::test]
async fn stalled_open_does_not_block_requests() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let (tx, rx) = mpsc::channel(1);
    app.rx = rx;
    let (req, reply) = request("language", 2);
    tx.send(req).await.unwrap();
    let opening = app.open_link(std::future::pending(), std::future::pending());
    tokio::select! {
        result = reply => { result??; },
        _ = opening => panic!("interrupted pending connection"),
        _ = tokio::time::sleep(Duration::from_millis(250)) => panic!("request blocked during open"),
    }
    Ok(())
}

#[path = "open_grace.rs"]
mod open_grace;

#[tokio::test]
async fn disconnect_just_after_open_error_skips_retry_delay() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let link = app
        .open_link(
            async { anyhow::bail!("socket closed") },
            tokio::task::yield_now(),
        )
        .await?;
    assert!(link.is_none());
    Ok(())
}

#[tokio::test]
async fn unavailable_preserves_the_selected_alias() {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = Pair::simulated(0, Model::lookup("A3048").unwrap());
    app.state.current = Some(pair.id.clone());
    app.state.pairs = vec![pair.clone()];
    app.reset("unavailable");
    assert_eq!(app.state.name, pair.name);
}

#[tokio::test]
async fn app_rules_wait_for_the_pending_reconnect_preset() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    app.state.simulate(Model::lookup("A3048").unwrap());
    app.state.profiles.save(1, &app.state.session)?;
    app.state.profiles.bind("1:music")?;
    let mut startup = Startup::default();
    assert!(app.rules_enabled(&startup));
    startup.restore_at = Some(Instant::now());
    assert!(!app.rules_enabled(&startup));
    Ok(())
}

#[tokio::test]
async fn disabled_allow_off_drops_deferred_off_cycle_restore() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    // User previously saved Off in cycle, then disabled Allow Off Mode.
    app.prefs
        .remember_control(pair.preference_key(), "allowOff", 0);
    app.prefs
        .remember_control(pair.preference_key(), "cycle", 7);
    app.apply_preferences();
    let deferred = app.restore_controls(None).await;
    assert!(
        !deferred.contains_key("cycle"),
        "cycle requiring Off must not stay deferred when allowOff is explicitly disabled: {deferred:?}"
    );

    // Even without a saved allowOff, a confirmed allowOff=0 report from the device
    // means startup must stop deferring a cycle that requires Off.
    app.prefs = Preferences::default();
    app.prefs
        .remember_control(pair.preference_key(), "cycle", 7);
    app.apply_preferences();
    app.state.session.device = plasmapods::Device {
        model: Some(model),
        ..Default::default()
    };
    let mut startup = Startup::default();
    app.pair_restore().waiting = app.restore_controls(None).await;
    assert_eq!(app.pair_restore().waiting.get("cycle"), Some(&7));
    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x34, 2, 0, 0, 0])
    );
    app.retry_waiting(&mut startup, None).await;
    assert!(
        !app.pair_restore().waiting.contains_key("cycle"),
        "confirmed allowOff=0 must drop the waiting Off cycle: {:?}",
        app.pair_restore().waiting
    );

    // A manual allowOff toggle also cancels any deferred Off cycle from startup.
    app.pair_restore().waiting = [("cycle".into(), 7), ("optimized".into(), 0)].into();
    app.after_request(&request("allowOff", 1).0, false, &mut startup)
        .await;
    assert_eq!(app.pair_restore().waiting, [("optimized".into(), 0)].into());
    Ok(())
}

fn preset_for(model: Model, mode: u8) -> Result<crate::preferences::Preset> {
    let mut capture = Session::new("ready", false);
    capture.device = plasmapods::Device {
        model: Some(model),
        ..Default::default()
    };
    for frame in [
        [4, 0, 4, 0, 9, 0, 0x0d, mode, 0, 0, 0],
        [4, 0, 4, 0, 9, 0, 0x2e, 50, 0, 0, 0],
        [4, 0, 4, 0, 9, 0, 0x28, 2, 0, 0, 0],
    ] {
        assert!(capture.device.receive(&frame));
    }
    crate::preferences::Preset::capture(&capture)
}

pub(super) fn ready_pair(app: &mut App<'_>, model: Model) -> Pair {
    let pair = Pair::simulated(0, model);
    app.state.pairs = vec![pair.clone()];
    app.state.current = Some(pair.id.clone());
    app.state.session.status = "ready";
    app.state.session.device = plasmapods::Device {
        model: Some(model),
        ..Default::default()
    };
    pair
}

#[tokio::test]
async fn enabling_proximity_requests_keys_from_the_connected_pair() -> Result<()> {
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let (link, peer) = Link::local(device)?;
    app.apply(&request("proximity", 1).0, Some(&link), None)
        .await?;
    let mut frame = [0; 32];
    let n = peer.recv(&mut frame)?;
    assert_eq!(&frame[..n], crate::proximity::REQUEST);
    assert!(app.state.proximity);
    Ok(())
}

#[tokio::test]
async fn publishing_after_the_last_opt_out_clears_the_worker_and_nearby_readings() -> Result<()> {
    let Some((bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let mut app = app(&bus);
    let addr = bluer::Address([1; 6]);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    app.state.pairs[0].device = Some(session.adapter("hci0")?.device(addr)?);
    app.prefs.update(Some(addr.to_string()), "proximity", 1)?;
    app.apply_preferences();
    app.nearby.demo_lid(&pair.id, true, true);
    app.publish()?;
    assert!(app.nearby.has_target(addr));
    assert!(app.state.nearby.contains_key(&pair.id));

    // Replacing preferences can drop the last opt-in without calling Service::forget.
    app.prefs.update(Some(addr.to_string()), "proximity", 0)?;
    app.apply_preferences();
    app.publish()?;
    assert!(!app.nearby.has_target(addr));
    assert!(app.state.nearby_ids.is_empty());
    assert!(app.state.nearby.is_empty());

    app.prefs.update(Some(addr.to_string()), "proximity", 1)?;
    app.apply_preferences();
    app.publish()?;
    assert!(app.nearby.has_target(addr));
    assert_eq!(app.state.nearby_ids, [pair.id]);
    assert!(app.state.nearby.is_empty());
    Ok(())
}

#[tokio::test]
async fn aacp_retry_keeps_changes_made_after_the_replay() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.prefs
        .remember_control(pair.preference_key(), "conversation", 1);
    app.apply_preferences();
    let fresh_session = |app: &mut App<'_>| {
        app.state.session.device = plasmapods::Device {
            model: Some(model),
            ..Default::default()
        };
    };
    let replay = async |app: &mut App<'_>| {
        let mut startup = Startup::default();
        app.replay_saved(None, &mut startup).await;
        app.state
            .session
            .device
            .settings
            .get("conversation")
            .copied()
    };
    assert_eq!(replay(&mut app).await, Some(1));
    // A profile turns detection off for this session only.
    app.control("conversation", 0, None).await?;
    // The control socket fails while Bluetooth stays connected.
    fresh_session(&mut app);
    assert_eq!(replay(&mut app).await, None);
    // A Bluetooth reconnect replays the saved choice again.
    app.restore.rearm(&pair.id);
    fresh_session(&mut app);
    assert_eq!(replay(&mut app).await, Some(1));
    Ok(())
}

#[tokio::test]
async fn a_late_mode_report_settles_the_manual_choice() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let mode = |mode| [4, 0, 4, 0, 9, 0, 0x0d, mode, 0, 0, 0];
    let report = |app: &mut App<'_>, frame: &[u8]| {
        let event = app.state.session.report(frame).unwrap();
        app.confirm_manual_mode(event.mode);
    };
    report(&mut app, &mode(1));
    // The AirPods confirm the choice only after the readback window.
    for (choice, late, saved) in [(2, 2, Some(&2)), (3, 1, Some(&2))] {
        let before = app.state.saved_controls.get("mode").copied();
        app.state.session.sent("mode", choice);
        app.pair_restore().save_pending_mode = Some(choice);
        assert!(app.waiting());
        let deadline = app.state.session.edit_deadline().unwrap();
        app.state.session.expire_edits(deadline);
        assert!(!app.waiting());
        assert_eq!(app.state.saved_controls.get("mode").copied(), before);
        report(&mut app, &[4, 0, 4, 0, 9, 0, 0x28, 2, 0, 0, 0]);
        report(&mut app, &mode(late));
        assert_eq!(app.state.saved_controls.get("mode"), saved, "{choice}");
    }
    // A different report settled the last choice. A later match is not a confirmation.
    report(&mut app, &mode(3));
    assert_eq!(app.state.saved_controls.get("mode"), Some(&2));
    // A newer choice of the current mode needs no write but supersedes the pending save.
    app.state.session.sent("mode", 2);
    app.pair_restore().save_pending_mode = Some(2);
    let busy = app.choose_control("mode", 3, None).await.unwrap_err();
    assert_eq!(busy.to_string(), "Listening mode change in progress");
    let deadline = app.state.session.edit_deadline().unwrap();
    app.state.session.expire_edits(deadline);
    app.choose_control("mode", 3, None).await?;
    let state = serde_json::to_value(&app.state)?;
    assert!(state["device"]["pendingEdits"].get("mode").is_none());
    assert_eq!(app.state.saved_controls.get("mode"), Some(&3));
    report(&mut app, &mode(2));
    assert_eq!(app.state.saved_controls.get("mode"), Some(&3));

    // An answer to an expired choice must not consume a newer manual save.
    app.state.session.sent("mode", 3);
    let deadline = app.state.session.edit_deadline().unwrap();
    app.state.session.expire_edits(deadline);
    app.state.session.sent("mode", 4);
    app.pair_restore().save_pending_mode = Some(4);
    report(&mut app, &mode(3));
    assert!(app.waiting());
    assert!(app.state.session.error.is_empty());
    report(&mut app, &mode(4));
    assert_eq!(app.state.saved_controls.get("mode"), Some(&4));
    Ok(())
}

fn confirm_mode_two(app: &mut App<'_>) {
    let frame = [4, 0, 4, 0, 9, 0, 0x0d, 2, 0, 0, 0];
    let reading = app.state.session.report(&frame).unwrap();
    app.confirm_manual_mode(reading.mode);
    assert_eq!(app.state.saved_controls.get("mode"), Some(&2));
}

#[tokio::test]
async fn failed_replacement_preserves_the_manual_mode_save() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.session.sent("mode", 2);
    app.pair_restore().save_pending_mode = Some(2);
    let deadline = app.state.session.edit_deadline().unwrap();
    app.state.session.expire_edits(deadline);

    let error = app
        .send_control("mode", 3, async |_| anyhow::bail!("socket closed"))
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Could not send command");
    confirm_mode_two(&mut app);
    Ok(())
}

#[tokio::test]
async fn duplicate_request_preserves_the_manual_mode_save() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.session.sent("mode", 2);
    app.pair_restore().save_pending_mode = Some(2);

    app.apply(&request("mode", 2).0, None, None).await?;
    assert_eq!(app.state.session.pending_mode(), Some(2));
    confirm_mode_two(&mut app);
    Ok(())
}

#[tokio::test]
async fn a_profile_matching_the_reading_supersedes_an_expired_mode() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.prefs.remember_control(pair.preference_key(), "mode", 4);
    app.apply_preferences();
    let mode = |value| [4, 0, 4, 0, 9, 0, 0x0d, value, 0, 0, 0];
    app.state.session.report(&mode(3)).unwrap();
    app.state.session.sent("mode", 2);
    app.pair_restore().save_pending_mode = Some(2);
    let deadline = app.state.session.edit_deadline().unwrap();
    app.state.session.expire_edits(deadline);

    app.apply_preset(preset_for(model, 3)?, None).await?;
    let state = serde_json::to_value(&app.state)?;
    assert!(state["device"]["pendingEdits"].get("mode").is_none());
    assert_eq!(state["device"]["settings"]["mode"], 3);
    assert_eq!(state["error"], "");
    assert_eq!(state["savedControls"]["mode"], 4);

    let late = app.state.session.report(&mode(2)).unwrap();
    app.confirm_manual_mode(late.mode);
    assert_eq!(app.state.saved_controls.get("mode"), Some(&4));
    Ok(())
}

#[tokio::test]
async fn rejected_history_opt_in_preserves_saved_readings() -> Result<()> {
    use std::{env, fs, path::Path};
    const UNWRITABLE: &str = "/proc/plasmapods-history-unsaved";
    const KEY: &str = "00:11:22:33:44:55";
    if let Some(root) = env::var_os("PLASMAPODS_TEST_HISTORY") {
        let config = env::var_os("XDG_CONFIG_HOME").unwrap();
        assert!(config == root || config == UNWRITABLE);
        assert_eq!(env::var_os("XDG_STATE_HOME").as_ref(), Some(&root));
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.state.pairs[0].id = KEY.into();
        app.state.current = Some(KEY.into());
        app.state.demo = false;
        app.prefs = Preferences::load();
        app.apply_preferences();
        let error = app.history_command(&request("history", 1).0).unwrap_err();
        let file = Path::new(&root).join(format!("plasmapods/history/{KEY}.json"));
        if file.is_dir() {
            assert_eq!(error.to_string(), "Battery history unavailable");
            let saved = Preferences::load();
            saved.ensure_loaded()?;
            assert!(!saved.get(Some(KEY)).history);
        } else {
            assert_eq!(error.to_string(), "Could not save settings");
        }
        assert!(!app.state.history_enabled);
        return Ok(());
    }

    // Keep both XDG roots private without changing the environment of parallel tests.
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("plasmapods");
    fs::create_dir_all(dir.join("history"))?;
    let file = dir.join(format!("history/{KEY}.json"));
    let readings = r#"[{"at":123,"levels":[70,65,null]}]"#;
    fs::write(&file, readings)?;
    let settings = dir.join("preferences.json");
    fs::write(&settings, "{")?;
    let run = async |config: &Path| -> Result<()> {
        let status = Command::new(env::current_exe()?)
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .env("PLASMAPODS_TEST_HISTORY", tmp.path())
            .env("XDG_CONFIG_HOME", config)
            .env("XDG_STATE_HOME", tmp.path())
            .status()
            .await?;
        assert!(status.success());
        Ok(())
    };
    run(tmp.path()).await?;
    assert_eq!(fs::read_to_string(&file)?, readings);
    run(Path::new(UNWRITABLE)).await?;
    assert_eq!(fs::read_to_string(&file)?, readings);

    // Block removal even when the tests run as root, with writable preferences.
    fs::remove_file(settings)?;
    fs::remove_file(&file)?;
    fs::create_dir(file)?;
    run(tmp.path()).await?;
    Ok(())
}

#[tokio::test]
async fn initial_snapshot_does_not_count_as_a_fresh_report() -> Result<()> {
    use std::time::Duration;
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let device = &mut app.state.session.device;
    assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, 70, 2, 0]));
    app.history_command(&request("history", 1).0)?;
    let (at, discharge) = app.history.demo_discharge(&pair.preference_key());
    for (offset, level) in [(450, 68), (900, 66), (1350, 64)] {
        let device = &mut app.state.session.device;
        assert!(device.receive(&[4, 0, 4, 0, 4, 0, 1, 4, 1, level, 2, 0]));
        let time = Duration::from_secs(at + offset);
        discharge.record(device, time);
        let expected = if offset == 1350 {
            Some((16, 240))
        } else {
            None
        };
        assert_eq!(discharge.estimate(0, time), expected);
    }
    Ok(())
}

#[tokio::test]
async fn pinned_off_preset_waits_for_mode_and_allow_off() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.prefs
        .set_preset(pair.preference_key(), Some(preset_for(model, 1)?));
    app.prefs
        .remember_control(pair.preference_key(), "allowOff", 1);
    app.apply_preferences();

    let mut startup = Startup::default();
    app.state.session.sent("allowOff", 1);
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_none());

    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());

    // Losing allowOff during the settling window cancels restore_at.
    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x34, 2, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_none());

    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());
    app.restore_listening(&mut startup, None).await;
    assert_eq!(app.state.session.device.settings.get("mode"), Some(&1));
    Ok(())
}

#[tokio::test]
async fn pinned_anc_preset_waits_for_single_bud_permission() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.prefs
        .set_preset(pair.preference_key(), Some(preset_for(model, 2)?));
    app.apply_preferences();

    let mut startup = Startup::default();
    // If mode arrives before wear, a single-bud wear report during settling cancels restore_at.
    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());
    assert!(app.state.session.device.receive(&[4, 0, 4, 0, 6, 0, 0, 1]));
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_none());

    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x1b, 1, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());
    Ok(())
}

#[tokio::test]
async fn failed_app_profile_keeps_waiting_reconnect_restore() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    let off = preset_for(model, 1)?;
    app.prefs.set_preset(pair.preference_key(), Some(off));
    let mut capture = Session::new("ready", false);
    capture.device = plasmapods::Device {
        model: Some(model),
        ..Default::default()
    };
    assert!(
        capture
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x0d, 1, 0, 0, 0])
    );
    let profiles = app.prefs.profiles.entry(pair.preference_key()).or_default();
    profiles.save(1, &capture)?;
    profiles.bind("1:music")?;
    app.apply_preferences();

    let mut startup = Startup::default();
    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_none());

    // App rule requiring Off fails while allowOff is unconfirmed; reconnect restore must survive.
    app.on_application(Some("music".into()), None, Some(&mut startup))
        .await;
    assert!(!app.pair_restore().mode_done);

    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());
    Ok(())
}

#[tokio::test]
async fn unrelated_requests_keep_pending_listening_restore() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.state.simulate(model);
    app.prefs.remember_control(pair.preference_key(), "mode", 2);
    app.apply_preferences();

    let mut startup = Startup::default();
    app.schedule_restore(&mut startup);
    let scheduled = startup.restore_at.expect("saved mode arms restore_at");

    for (key, value, text) in [
        ("volume", 55, None),
        ("language", 2, None),
        ("clearHistory", 1, None),
        ("select", 0, Some(pair.id.clone())),
        ("remember.level", 80, None),
        ("remember.conversation", 0, None),
        ("conversation", 0, None),
    ] {
        let (mut req, reply) = request(key, value);
        req.target = Some(pair.id.clone());
        req.text = text;
        assert!(!app.request(req, None, &mut startup).await?);
        reply.await??;
        assert!(!app.pair_restore().mode_done, "{key} canceled restore");
        assert_eq!(startup.restore_at, Some(scheduled));
    }

    // Disabling allowOff during settling cancels a pending Off restore immediately.
    app.prefs.remember_control(pair.preference_key(), "mode", 1);
    app.apply_preferences();
    assert!(
        app.state
            .session
            .device
            .receive(&[4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0])
    );
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());
    let (mut req, reply) = request("remember.allowOff", 0);
    req.target = Some(pair.id.clone());
    assert!(!app.request(req, None, &mut startup).await?);
    reply.await??;
    assert!(startup.restore_at.is_none());
    assert!(!app.pair_restore().mode_done);
    Ok(())
}

#[tokio::test]
async fn listening_and_restore_requests_consume_pending_restore() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.state.simulate(model);

    for (key, value) in [("remember.mode", 3), ("restore", 0)] {
        app.restore = Restore::default();
        app.prefs
            .set_preset(pair.preference_key(), Some(preset_for(model, 2)?));
        app.apply_preferences();
        let mut startup = Startup::default();
        app.schedule_restore(&mut startup);
        assert!(startup.restore_at.is_some());

        let (mut req, reply) = request(key, value);
        req.target = Some(pair.id.clone());
        assert!(!app.request(req, None, &mut startup).await?);
        reply.await??;
        assert!(
            app.pair_restore().mode_done,
            "{key} did not consume restore"
        );
        assert!(startup.restore_at.is_none());
    }
    Ok(())
}

// Run by scripts/check with a settings directory that cannot be created.
#[tokio::test]
#[ignore = "requires an unwritable XDG_CONFIG_HOME"]
async fn hd_opt_out_holds_when_settings_cannot_be_saved() {
    assert!(
        std::env::var("XDG_CONFIG_HOME")
            .unwrap()
            .starts_with("/proc/")
    );
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    app.state.demo = false;
    let pair = Pair::simulated(0, Model::lookup("A3048").unwrap());
    app.state.current = Some(pair.id.clone());
    app.state.pairs = vec![pair.clone()];
    app.prefs
        .remember_hd(pair.preference_key(), Some(crate::microphone::Mode::Stereo));
    app.apply_preferences();
    assert!(app.remember_hd(None).is_err());
    // Stereo returning later on this connection must not bring HD back.
    assert!(app.state.remembered_hd.is_none());
    let key = pair.preference_key();
    assert!(app.prefs.get(Some(&key)).remembered_hd.is_none());
}

#[tokio::test]
async fn pinned_settings_survive_partial_reconnect_reports() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    ready_pair(&mut app, model);
    for (key, value) in [("mode", 3), ("conversation", 0), ("level", 0)] {
        app.control(key, value, None).await?;
    }
    app.preference("restore", 1)?;
    let mut startup = Startup::default();
    app.state.session.device.settings.clear();
    app.replay_saved(None, &mut startup).await;
    app.control("mode", 3, None).await?;
    app.schedule_restore(&mut startup);
    assert!(startup.restore_at.is_some());
    app.restore_listening(&mut startup, None).await;
    let settings = &app.state.session.device.settings;
    assert_eq!(settings.get("conversation"), Some(&0));
    assert_eq!(settings.get("level"), Some(&0));
    Ok(())
}

mod audio_readback;
mod case_reports;
mod control_refresh;
mod control_replay;
mod control_saving;
mod hd_call;
mod listening_profiles;
pub(super) mod mpris;
mod mpris_checks;
mod notifications;
pub(crate) mod pulse;

#[test]
fn reconnect_restores_stereo_before_the_next_conversation() -> Result<()> {
    pulse::isolated(reconnect_during_speech)
}

#[tokio::main(flavor = "current_thread")]
async fn reconnect_during_speech() -> Result<()> {
    let (_daemon, _player, bus, _) = mpris::setup(false).await?;
    let mut app = app(&bus);
    let pair = "00:11:22:33:44:55".parse()?;
    std::fs::write("volume", "32768 16384\n")?;
    app.start_conversation(pair);
    app.conversation.as_ref().unwrap().limit(25, true).await;
    pulse::wait_for("16384 8192").await?;

    app.reset("unavailable");
    app.reset("sync");
    app.start_conversation(pair);
    let next = app.conversation.take().unwrap();
    next.relative(25, true).await;
    pulse::wait_for("8192 4096")
        .await
        .context("new fade used the lowered levels")?;
    next.shutdown().await;
    assert_eq!(std::fs::read_to_string("volume")?, "32768 16384\n");
    Ok(())
}

#[test]
fn profile_disabling_conversation_restores_volume_and_cancels_resume() -> Result<()> {
    pulse::isolated(profile_during_speech)
}

#[tokio::main(flavor = "current_thread")]
async fn profile_during_speech() -> Result<()> {
    let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    ready_pair(&mut app, model);
    app.control("mode", 3, None).await?;
    app.control("conversation", 1, None).await?;
    app.state.duck = 25;
    std::fs::write("volume", "40000\n")?;
    app.start_conversation("00:11:22:33:44:55".parse()?);
    let speech = |status| [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    app.conversation_event(&speech(1)).await;
    pulse::wait_for("16384").await?;
    let off = preset_for(model, 3)?;
    app.apply_preset(off, None).await?;
    assert_eq!(app.state.session.device.settings["conversation"], 0);
    pulse::wait_for("40000")
        .await
        .context("profile left volume low")?;

    app.state.duck_mode = 2;
    app.state.duck_resume = true;
    app.control("conversation", 1, None).await?;
    pulse::music_stream(false)?;
    app.conversation_event(&speech(1)).await;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    app.apply_preset(off, None).await?;
    // Re-enabling detection must not resurrect the previous pause ticket.
    app.control("conversation", 1, None).await?;
    app.conversation_event(&speech(6)).await;
    mpris_checks::assert_no_call(&mut calls, "re-enabled speech detection").await;
    Ok(())
}

#[test]
fn hd_recording_cancels_a_missed_speech_start() -> Result<()> {
    pulse::isolated(hd_during_missed_speech)
}

#[tokio::main(flavor = "current_thread")]
async fn hd_during_missed_speech() -> Result<()> {
    let (_daemon, _player, bus, _) = mpris::setup(false).await?;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    ready_pair(&mut app, model);
    app.control("conversation", 1, None).await?;
    app.state.duck_mode = 1;
    app.state.duck = 25;
    std::fs::write("volume", "40000\n")?;
    app.start_conversation("00:11:22:33:44:55".parse()?);
    std::fs::write("gone", "")?;
    app.conversation_event(&[4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 1])
        .await;
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        while !std::path::Path::new("observed-missing").exists() {
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
    })
    .await
    .context("worker did not observe the missing output")?;
    app.state.microphone.capture_for_test();
    app.hold_conversation_for_hd().await;
    std::fs::remove_file("gone")?;
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    assert_eq!(
        std::fs::read_to_string("volume")?,
        "40000\n",
        "deferred fade lowered the volume during HD recording"
    );
    if let Some(worker) = app.conversation.take() {
        worker.shutdown().await;
    }
    Ok(())
}

#[test]
fn auto_pause_uses_live_wear_reports_and_current_preferences() -> Result<()> {
    pulse::isolated(wear_reports)
}

async fn report_positions(app: &mut App<'_>, positions: [u8; 2]) {
    let before = app.state.session.device.worn;
    let [primary, secondary] = positions;
    let frame = [4, 0, 4, 0, 6, 0, primary, secondary];
    let event = app.state.session.report(&frame).expect("valid positions");
    app.wear_change("00:11:22:33:44:55".parse().unwrap(), before, event.pause)
        .await;
}

#[tokio::main(flavor = "current_thread")]
async fn wear_reports() -> Result<()> {
    let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    std::fs::write("volume", "40000\n")?;
    pulse::music_stream(false)?;
    app.preference("pauseLast", 1)?;
    for positions in [[0, 0], [0, 1], [1, 0]] {
        report_positions(&mut app, positions).await;
        assert!(calls.try_recv().is_err());
    }
    assert!(
        app.state
            .session
            .report(&[4, 0, 4, 0, 6, 0, 1, 4])
            .is_none()
    );
    assert_eq!(app.state.session.device.worn, Some(1));
    report_positions(&mut app, [1, 1]).await;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    report_positions(&mut app, [0, 1]).await;
    assert_eq!(
        timeout(Duration::from_secs(1), calls.recv()).await?,
        Some("Play")
    );

    pulse::music_stream(false)?;
    report_positions(&mut app, [0, 0]).await;
    app.preference("pauseLast", 0)?;
    report_positions(&mut app, [0, 1]).await;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    app.preference("pause", 0)?;
    app.preference("pause", 1)?;
    report_positions(&mut app, [0, 0]).await;
    mpris_checks::assert_no_call(&mut calls, "re-enabled auto-pause").await;
    Ok(())
}

#[tokio::test]
async fn a_session_reset_withdraws_pending_edits() {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let published =
        |app: &App<'_>| serde_json::to_value(&app.state).unwrap()["device"]["pendingEdits"].clone();
    app.state.session.sent("press", 2);
    assert_eq!(
        published(&app),
        serde_json::json!({"press": {"value": 2, "state": "sent"}})
    );
    // A pair switch or a lost link resets the session before replaying saved choices.
    app.reset("starting");
    assert_eq!(published(&app), serde_json::json!({}));
}

#[tokio::test]
async fn a_reading_confirms_level_while_a_preset_covers_it() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.control("mode", 4, None).await?;
    app.choose_control("level", 50, None).await?;
    app.preference("restore", 1)?;
    assert!(app.state.restore);
    assert!(!app.state.saved_controls.contains_key("level"));

    app.state.session.sent("level", 0);
    let state = serde_json::to_value(&app.state)?;
    assert_eq!(
        state["device"]["pendingEdits"]["level"],
        serde_json::json!({"value": 0, "state": "sent"})
    );
    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x2e, 0, 0, 0, 0]);
    let state = serde_json::to_value(&app.state)?;
    assert_eq!(state["device"]["pendingEdits"], serde_json::json!({}));
    assert_eq!(state["device"]["settings"]["level"], 0);
    assert!(state["savedControls"].get("level").is_none());
    Ok(())
}

#[tokio::test]
async fn reconnect_clears_toggle_edits_and_replays_saved_choices() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    let published =
        |app: &App<'_>| serde_json::to_value(&app.state).unwrap()["device"]["pendingEdits"].clone();
    for (key, value) in [("allowOff", 1), ("conversation", 0)] {
        app.prefs
            .remember_control(pair.preference_key(), key, value);
        app.state.session.sent(key, value);
    }
    assert_eq!(
        published(&app),
        serde_json::json!({
            "allowOff": {"value": 1, "state": "sent"},
            "conversation": {"value": 0, "state": "sent"}
        })
    );

    app.reset("starting");
    assert_eq!(published(&app), serde_json::json!({}));
    ready_pair(&mut app, model);
    let mut startup = Startup::default();
    // The demo adapter supplies an immediate Reading for each replayed write.
    app.replay_saved(None, &mut startup).await;
    assert_eq!(app.state.session.device.settings["allowOff"], 1);
    assert_eq!(app.state.session.device.settings["conversation"], 0);
    assert_eq!(published(&app), serde_json::json!({}));
    Ok(())
}
