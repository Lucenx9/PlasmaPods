use super::*;
use std::{env, fs, path::PathBuf};

// Only the child uses the unavailable store, leaving parallel tests alone.
async fn using_unwritable_store() -> Result<bool> {
    const UNWRITABLE: &str = "/proc/plasmapods-unsaved";
    if env::var("XDG_CONFIG_HOME").as_deref() != Ok(UNWRITABLE)
        || env::var("XDG_STATE_HOME").as_deref() != Ok(UNWRITABLE)
    {
        let status = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .env("XDG_CONFIG_HOME", UNWRITABLE)
            .env("XDG_STATE_HOME", UNWRITABLE)
            .status()
            .await?;
        assert!(status.success());
        return Ok(false);
    }
    Ok(true)
}

#[tokio::test]
async fn save_failure_after_control_write() -> Result<()> {
    if !using_unwritable_store().await? {
        return Ok(());
    }
    let (_daemon, bus) = private_bus().await;
    for (command, key, opcode) in [
        ("remember.conversation", "conversation", 0x28),
        ("microphone", "microphone", 1),
    ] {
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        // Use the real store and wait for byte fixtures instead of a demo echo.
        app.state.demo = false;
        app.state
            .session
            .report(&[4, 0, 4, 0, 9, 0, opcode, 1, 0, 0, 0])
            .unwrap();
        app.publish()?;
        let (mut req, reply) = request(command, 0);
        req.target = Some(pair.id);
        let mut startup = Startup::default();
        app.request(req, None, &mut startup).await?;
        let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
        let result = reply.await?.map_err(|error| error.to_string());
        assert_eq!(result, Ok(state["revision"].as_u64().unwrap()));
        assert_eq!(state["error"], "Could not save settings");
        assert_eq!(state["device"]["settings"][key], 1);
        assert_eq!(
            state["device"]["pendingEdits"][key],
            serde_json::json!({"state": "sent", "value": 0})
        );
        assert_eq!(state["savedControls"], serde_json::json!({}));
        assert_eq!(state.get("microphoneSide"), Some(&serde_json::Value::Null));

        // Wait can skip revision 2 and see the notification refresh first.
        app.state
            .session
            .report(&[4, 0, 4, 0, 9, 0, 0x0d, 2, 0, 0, 0])
            .unwrap();
        let confirmation = app.state.session.device.command(key, 0).unwrap();
        app.state.session.report(&confirmation).unwrap();
        app.publish()?;
        let refreshed: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
        assert_eq!(refreshed["error"], "Could not save settings");
        assert_eq!(refreshed["device"]["settings"][key], 0);
        assert!(refreshed["device"]["pendingEdits"].get(key).is_none());
    }
    Ok(())
}

#[tokio::test]
async fn missing_preference_key_after_write_keeps_the_edit_until_retry() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.pairs.clear();
    app.state.demo = false;
    app.choose_control("level", 0, None).await?;
    let state = serde_json::to_value(&app.state)?;
    assert_eq!(state["error"], "Device unavailable");
    assert_eq!(state["device"]["pendingEdits"]["level"]["value"], 0);
    assert!(state["savedControls"].get("level").is_none());

    app.state.pairs.push(pair);
    app.state.demo = true;
    app.choose_control("level", 0, None).await?;
    let state = serde_json::to_value(&app.state)?;
    assert_eq!(state["error"], "");
    assert_eq!(state["savedControls"]["level"], 0);
    Ok(())
}

#[tokio::test]
async fn history_failure_keeps_the_microphone_save_warning() -> Result<()> {
    if !using_unwritable_store().await? {
        return Ok(());
    }
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.pairs[0].id = "00:11:22:33:44:55".into();
    app.state.current = Some(app.state.pairs[0].id.clone());
    app.state.demo = false;
    app.state.history_enabled = true;
    app.choose_microphone_side(0, None).await?;
    assert_eq!(app.state.session.error, "Could not save settings");

    let frame = [4, 0, 4, 0, 4, 0, 1, 4, 1, 70, 2, 0];
    app.state.session.report(&frame).unwrap();
    app.update_readings(&frame);
    app.publish()?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["history"]["unavailable"], true);
    assert_eq!(state["error"], "Could not save settings");
    Ok(())
}

#[tokio::test]
async fn scheduled_mode_restore_keeps_the_microphone_save_warning() -> Result<()> {
    if !using_unwritable_store().await? {
        return Ok(());
    }
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    app.prefs.remember_control(pair.preference_key(), "mode", 2);
    app.apply_preferences();
    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x0d, 2, 0, 0, 0])
        .unwrap();
    let mut startup = Startup::default();
    app.schedule_restore(&mut startup);
    let (mut req, reply) = request("microphone", 0);
    req.target = Some(pair.id);
    app.request(req, None, &mut startup).await?;
    assert_eq!(reply.await??, 1);
    assert!(startup.restore_at.is_some());
    app.restore_listening(&mut startup, None).await;
    app.publish()?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["device"]["pendingEdits"]["microphone"]["value"], 0);
    assert_eq!(state.get("microphoneSide"), Some(&serde_json::Value::Null));
    assert_eq!(state["error"], "Could not save settings");
    Ok(())
}

#[tokio::test]
async fn choosing_a_saved_level_keeps_the_conversation_save_warning() -> Result<()> {
    if !using_unwritable_store().await? {
        return Ok(());
    }
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    app.prefs
        .remember_control(pair.preference_key(), "level", 33);
    app.apply_preferences();
    app.choose_control("conversation", 0, None).await?;
    app.choose_control("level", 33, None).await?;
    let state = serde_json::to_value(&app.state)?;
    assert_eq!(state["savedControls"], serde_json::json!({"level": 33}));
    assert_eq!(state["error"], "Could not save settings");

    // Resolving a second failed choice must leave the first one visible.
    app.choose_control("level", 34, None).await?;
    app.choose_control("level", 33, None).await?;
    assert_eq!(
        serde_json::to_value(&app.state)?["error"],
        "Could not save settings"
    );
    app.reset("starting");
    assert_eq!(serde_json::to_value(&app.state)?["error"], "");
    Ok(())
}

#[tokio::test]
async fn returning_to_the_saved_microphone_side_clears_its_warning() -> Result<()> {
    if !using_unwritable_store().await? {
        return Ok(());
    }
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    app.prefs.set_microphone_side(pair.preference_key(), 1);
    app.apply_preferences();
    app.choose_microphone_side(0, None).await?;
    assert_eq!(
        serde_json::to_value(&app.state)?["error"],
        "Could not save settings"
    );
    app.choose_microphone_side(1, None).await?;
    assert_eq!(serde_json::to_value(&app.state)?["error"], "");
    Ok(())
}

pub(super) async fn private_store() -> Result<Option<PathBuf>> {
    let Some(root) = env::var_os("PLASMAPODS_TEST_RECOVERY") else {
        let tmp = tempfile::tempdir()?;
        let status = Command::new(env::current_exe()?)
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .env("XDG_CONFIG_HOME", tmp.path())
            .env("XDG_STATE_HOME", tmp.path())
            .env("PLASMAPODS_TEST_RECOVERY", tmp.path())
            .status()
            .await?;
        assert!(status.success());
        return Ok(None);
    };
    assert_eq!(env::var_os("XDG_CONFIG_HOME").as_ref(), Some(&root));
    assert_eq!(env::var_os("XDG_STATE_HOME").as_ref(), Some(&root));
    Ok(Some(PathBuf::from(root).join("plasmapods")))
}

#[tokio::test]
async fn invalid_history_level_leaves_the_file_and_other_pairs_intact() -> Result<()> {
    let Some(store) = private_store().await? else {
        return Ok(());
    };
    let dir = store.join("history");
    fs::create_dir_all(&dir)?;
    let bad = "00:11:22:33:44:55";
    let good = "00:11:22:33:44:56";
    let file = dir.join(format!("{bad}.json"));
    let valid = serde_json::json!({"at":123,"levels":[100,0,null]});
    let corrupt = serde_json::json!([valid, {"at":456,"levels":[null,101,42]}]).to_string();
    fs::write(&file, &corrupt)?;
    fs::write(dir.join(format!("{good}.json")), format!("[{valid}]"))?;

    let mut history = crate::history::History::default();
    let view = serde_json::to_value(history.view(Some(bad), true, false))?;
    assert_eq!(view["unavailable"], true);
    assert_eq!(view["samples"], serde_json::json!([]));
    history.snapshot(bad, [Some(90), None, None], false)?;
    assert_eq!(fs::read_to_string(file)?, corrupt);
    let other = serde_json::to_value(history.view(Some(good), true, false))?;
    assert_eq!(other["samples"][0], valid);
    Ok(())
}

#[tokio::test]
async fn failed_offline_history_removal_publishes_saved_opt_out() -> Result<()> {
    let Some(store) = private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let id = "00:11:22:33:44:55";
    app.state.pairs[0].id = id.into();
    app.state.current = Some(id.into());
    app.state.demo = false;
    app.state.session.device.levels[0] = Some(70);
    app.history_command(&request("history", 1).0)?;
    app.reset("offline");
    app.publish()?;

    // Block removal while leaving the consent preference writable.
    let file = store.join(format!("history/{id}.json"));
    fs::remove_file(&file)?;
    fs::create_dir(&file)?;
    let (mut req, reply) = request("history", 0);
    req.target = Some(id.into());
    app.idle(req).await?;
    assert_eq!(
        reply.await?.unwrap_err().to_string(),
        "Battery history unavailable"
    );
    assert!(!Preferences::load().get(Some(id)).history);
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["history_enabled"], false);
    assert_eq!(state["history"]["samples"], serde_json::json!([]));
    assert_eq!(state["history"]["unavailable"], true);

    // A restart drops the in-memory error. The file must still be erasable from the widget.
    app.history = Default::default();
    app.prefs = Preferences::load();
    app.apply_preferences();
    app.publish()?;
    assert!(app.state.history.unavailable);
    fs::remove_dir(&file)?;
    fs::write(&file, "[]")?;
    app.history_command(&request("clearHistory", 1).0)?;
    app.publish()?;
    assert!(!app.state.history.unavailable);
    assert!(!file.exists());
    Ok(())
}

#[tokio::test]
async fn battery_history_resumes_after_a_failed_write() -> Result<()> {
    let Some(store) = private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.pairs[0].id = "00:11:22:33:44:55".into();
    app.state.current = Some(app.state.pairs[0].id.clone());
    app.state.demo = false;
    // A dangling link in place of the folder blocks writes, as a full disk would.
    fs::create_dir_all(&store)?;
    let dir = store.join("history");
    std::os::unix::fs::symlink("missing/folder", &dir)?;
    let frame = [4, 0, 4, 0, 4, 0, 1, 4, 1, 70, 2, 0];
    app.state.session.report(&frame).unwrap();
    let saved = |app: &mut App<'_>| -> Result<_> {
        app.publish()?;
        let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
        let samples = state["history"]["samples"].as_array().unwrap().len();
        Ok((state["error"].clone(), samples))
    };
    let failed = ("Battery history unavailable".into(), 0);
    // The opt-in is saved, so the command succeeds and the warning ends with its cause.
    app.history_command(&request("history", 1).0)?;
    assert_eq!(saved(&mut app)?, failed);
    app.update_readings(&frame);
    assert_eq!(saved(&mut app)?, failed);
    fs::remove_file(&dir)?;
    app.update_readings(&frame);
    assert_eq!(saved(&mut app)?, ("".into(), 1));
    assert!(dir.join("00:11:22:33:44:55.json").exists());
    Ok(())
}

#[tokio::test]
async fn clearing_failed_history_removes_its_warning() -> Result<()> {
    let Some(store) = private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.pairs[0].id = "00:11:22:33:44:55".into();
    app.state.current = Some(app.state.pairs[0].id.clone());
    app.state.demo = false;
    app.state.history_enabled = true;
    // A dangling link reads as no history but cannot be written.
    let blocker = store.join("history");
    fs::create_dir_all(&store)?;
    std::os::unix::fs::symlink("missing", &blocker)?;
    let frame = [4, 0, 4, 0, 4, 0, 1, 4, 1, 70, 2, 0];
    app.state.session.report(&frame).unwrap();
    app.update_readings(&frame);
    app.publish()?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["error"], "Battery history unavailable");

    fs::remove_file(blocker)?;
    app.history_command(&request("clearHistory", 1).0)?;
    app.publish()?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["history"]["unavailable"], false);
    assert_eq!(state["error"], "");
    Ok(())
}

#[tokio::test]
async fn recovered_store_clears_only_choices_it_persisted() -> Result<()> {
    let Some(blocker) = private_store().await? else {
        return Ok(());
    };
    fs::File::create_new(&blocker)?;
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    let id = pair.preference_key();
    app.prefs.remember_control(id.clone(), "conversation", 1);
    app.apply_preferences();
    app.choose_control("conversation", 0, None).await?;
    app.choose_microphone_side(0, None).await?;
    fs::remove_file(blocker)?;

    // Pause writes the last committed preferences, without either failed choice.
    app.preference("pause", 0)?;
    let persisted = Preferences::load();
    persisted.ensure_loaded()?;
    assert!(!persisted.get(Some(&id)).pause);
    assert_eq!(persisted.controls(Some(&id))["conversation"], 1);
    assert_eq!(persisted.get(Some(&id)).microphone_side, None);
    assert_eq!(app.state.session.error, "Could not save settings");

    // Persist the failed choices one at a time, without more AACP commands.
    let mut next = app.prefs.clone();
    next.set_microphone_side(id.clone(), 0);
    app.commit_preferences(next)?;
    assert_eq!(app.state.session.error, "Could not save settings");
    let mut next = app.prefs.clone();
    next.remember_control(id.clone(), "conversation", 0);
    app.commit_preferences(next)?;
    let persisted = Preferences::load();
    assert_eq!(persisted.controls(Some(&id))["conversation"], 0);
    assert_eq!(persisted.get(Some(&id)).microphone_side, Some(0));
    app.publish()?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["error"], "");
    Ok(())
}

#[tokio::test]
async fn resolving_microphone_keeps_the_confirmed_mode_save_warning() -> Result<()> {
    if !using_unwritable_store().await? {
        return Ok(());
    }
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.demo = false;
    app.prefs.set_microphone_side(pair.preference_key(), 1);
    app.prefs.remember_control(pair.preference_key(), "mode", 3);
    app.apply_preferences();
    app.choose_microphone_side(0, None).await?;
    app.choose_control("mode", 2, None).await?;
    let reading = |app: &mut App<'_>, mode| {
        let event = app
            .state
            .session
            .report(&[4, 0, 4, 0, 9, 0, 0x0d, mode, 0, 0, 0])
            .unwrap();
        app.confirm_manual_mode(event.mode);
    };
    reading(&mut app, 2);
    app.choose_microphone_side(1, None).await?;
    app.publish()?;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["device"]["settings"]["mode"], 2);
    assert_eq!(state["savedControls"]["mode"], 3);
    assert_eq!(state["error"], "Could not save settings");

    // A Reading alone does not withdraw the unsaved choice. Selecting it does.
    reading(&mut app, 3);
    assert_eq!(app.state.session.error, "Could not save settings");
    app.choose_control("mode", 3, None).await?;
    assert_eq!(app.state.session.error, "");
    Ok(())
}

#[tokio::test]
async fn forgetting_the_pair_clears_its_save_warnings() -> Result<()> {
    let Some(blocker) = private_store().await? else {
        return Ok(());
    };
    fs::File::create_new(&blocker)?;
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    // History keys are addresses even when the pair has no Bluetooth link.
    let id = "00:11:22:33:44:55";
    app.state.pairs[0].id = id.into();
    app.state.current = Some(id.into());
    app.state.demo = false;
    app.choose_control("conversation", 0, None).await?;
    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x28, 2, 0, 0, 0])
        .unwrap();
    let (mut req, reply) = request("forgetPair", 0);
    req.target = Some(id.into());
    req.text = Some(id.into());
    assert!(app.erase_pair(&req, None).await.is_err());
    assert_eq!(app.state.session.error, "Could not save settings");
    fs::remove_file(blocker)?;
    let mut startup = Startup::default();
    app.request(req, None, &mut startup).await?;
    reply.await??;
    let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
    assert_eq!(state["device"]["pendingEdits"], serde_json::json!({}));
    assert_eq!(state["savedControls"], serde_json::json!({}));
    assert_eq!(state["error"], "");
    // A later mode Reading must not bring back the forgotten warning.
    app.state
        .session
        .report(&[4, 0, 4, 0, 9, 0, 0x0d, 2, 0, 0, 0])
        .unwrap();
    assert_eq!(app.state.session.error, "");
    Ok(())
}

#[tokio::test]
async fn forgetting_the_pair_drops_saved_choices_even_if_history_removal_fails() -> Result<()> {
    let Some(store) = private_store().await? else {
        return Ok(());
    };
    fs::create_dir(&store)?;
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    let id = "00:11:22:33:44:55";
    app.state.pairs[0].id = id.into();
    app.state.current = Some(id.into());
    app.state.demo = false;
    app.prefs.remember_control(id.into(), "press", 1);
    app.prefs.save()?;
    app.apply_preferences();
    assert_eq!(Preferences::load().controls(Some(id))["press"], 1);
    app.pair_restore().waiting = app.state.saved_controls.clone();
    app.pair_restore().failed.insert("press".into());
    assert_eq!(shown_error(&mut app), "Could not send command");

    fs::create_dir_all(store.join(format!("history/{id}.json")))?;
    let (mut req, reply) = request("forgetPair", 0);
    req.target = Some(id.into());
    req.text = Some(id.into());
    app.request(req, None, &mut Startup::default()).await?;
    assert_eq!(
        reply.await?.unwrap_err().to_string(),
        "Battery history unavailable"
    );
    let saved = Preferences::load();
    saved.ensure_loaded()?;
    assert!(saved.controls(Some(id)).is_empty());
    assert!(app.state.saved_controls.is_empty());
    assert!(app.pair_restore().waiting.is_empty());
    assert_eq!(shown_error(&mut app), "");
    Ok(())
}

#[tokio::test]
async fn pinning_a_choice_clears_its_save_warning() -> Result<()> {
    let Some(blocker) = private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let level = |value| [4, 0, 4, 0, 9, 0, 0x2e, value, 0, 0, 0];
    for (confirmed, expected) in [(0, ""), (50, "Could not save settings")] {
        fs::File::create_new(&blocker)?;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.state.demo = false;
        let mode = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];
        app.state.session.report(&mode).unwrap();
        app.choose_control("level", 0, None).await?;
        app.state.session.report(&level(confirmed)).unwrap();
        assert_eq!(app.state.session.error, "Could not save settings");
        fs::remove_file(&blocker)?;

        // The pin saves what the AirPods confirmed, which can differ from the choice.
        app.preference("restore", 1)?;
        assert_eq!(app.state.session.error, expected, "{confirmed}");

        // Only choosing the pinned value withdraws the unsaved choice.
        app.choose_control("level", 70, None).await?;
        assert_eq!(app.state.session.error, expected, "{confirmed}");
        app.choose_control("level", confirmed, None).await?;
        assert_eq!(app.state.session.error, "", "{confirmed}");
        fs::remove_file(blocker.join("preferences.json"))?;
        fs::remove_dir(&blocker)?;
    }
    Ok(())
}
