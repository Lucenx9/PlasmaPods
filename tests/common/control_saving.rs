use super::*;

#[tokio::test]
async fn save_failure_after_control_write() -> Result<()> {
    const UNWRITABLE: &str = "/proc/plasmapods-unsaved";
    if std::env::var("XDG_CONFIG_HOME").as_deref() != Ok(UNWRITABLE) {
        let status = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                std::thread::current().name().unwrap(),
                "--nocapture",
            ])
            .env("XDG_CONFIG_HOME", UNWRITABLE)
            .status()
            .await?;
        assert!(status.success());
        return Ok(());
    }

    let (_daemon, bus) = private_bus().await;
    for (command, key, opcode) in [
        ("remember.personal", "personal", 0x26),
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
        let mut startup = app.startup()?;
        app.request(req, None, &mut startup).await?;
        let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json)?;
        let result = reply.await?.map_err(|error| error.to_string());
        eprintln!(
            "{key}: revision={} reading={} pendingEdits={} error={} reply={result:?}",
            state["revision"],
            state["device"]["settings"][key],
            state["device"]["pendingEdits"],
            state["error"]
        );
        assert_eq!(result, Ok(state["revision"].as_u64().unwrap()));
        assert_eq!(state["error"], "Could not save settings");
        assert_eq!(state["device"]["settings"][key], 1);
        assert_eq!(
            state["device"]["pendingEdits"][key],
            serde_json::json!({"state": "sent", "value": 0})
        );
        assert_eq!(state["savedControls"], serde_json::json!({}));
        assert!(state["microphoneSide"].is_null());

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
