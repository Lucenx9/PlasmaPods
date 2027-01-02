use super::*;

#[tokio::test]
async fn unreadable_settings_must_not_look_like_a_new_hd_pair() -> Result<()> {
    let Some(store) = control_saving::private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    std::fs::create_dir_all(&store)?;
    let file = store.join("preferences.json");
    std::fs::write(&file, "{")?;
    app.prefs = Preferences::load();
    assert!(app.prefs.ensure_loaded().is_err());
    app.initialize_hd();
    let state = serde_json::to_value(&app.state)?;
    assert!(state["rememberedHD"].is_null());
    assert_eq!(state["hdMicDefault"], false);
    assert_eq!(state["hdMicKeepOn"], false);

    std::fs::remove_file(file)?;
    app.prefs = Preferences::load();
    app.initialize_hd();
    app.state.microphone.demo(true);
    let mut pending = true;
    assert_eq!(app.state.due_hd(&mut pending), None);
    app.state.hd_ear_deadline = None;
    assert_eq!(
        app.state.due_hd(&mut pending),
        Some(crate::microphone::Mode::Plain)
    );
    Ok(())
}

#[tokio::test]
async fn session_only_hd_after_forgetting_a_pair_stays_off_next_time() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let pair = ready_pair(&mut app, model);
    app.state.simulate(model);
    app.initialize_hd();
    let mut forget = request("forgetPair", 0).0;
    forget.text = Some(pair.id);
    app.erase_pair(&forget, None).await?;

    // Older widgets can still ask for this session only, without saving standby.
    app.hd_request(&request("sessionHD", 1).0, None).await?;
    app.hd_request(&request("hdMic", 0).0, None).await?;
    app.initialize_hd();
    assert!(app.state.remembered_hd.is_none());
    Ok(())
}

#[tokio::test]
async fn hd_trial_requires_fresh_permission_for_each_start() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A2031").unwrap();
    ready_pair(&mut app, model);
    app.state.simulate(model);
    for (key, value) in [
        ("tryHD", 3),
        ("hdMic", 1),
        ("sessionHD", 1),
        ("rememberHD", 2),
        ("hdMicDefault", 1),
        ("hdMicKeepOn", 1),
        ("hdMicDictation", 1),
    ] {
        assert!(
            app.apply(&request(key, value).0, None, None).await.is_err(),
            "{key}"
        );
    }
    for choice in [2, 1] {
        app.apply(&request("tryHD", choice).0, None, None).await?;
        let state = serde_json::to_value(&app.state)?;
        assert_eq!(state["hdMic"], "active");
        assert_eq!(
            state["hdMicTrial"],
            serde_json::json!({"dictation": choice == 2, "aac": false, "opus": false})
        );
        assert!(state["rememberedHD"].is_null());
        app.apply(&request("hdMicMute", 1).0, None, None).await?;
        assert!(app.apply(&request("tryHD", 1).0, None, None).await.is_err());
        app.apply(&request("hdMic", 0).0, None, None).await?;
        let stopped = serde_json::to_value(&app.state)?;
        assert!(stopped["hdMic"].is_null());
        assert_eq!(stopped["hdMicTrial"]["dictation"], false);
    }
    Ok(())
}

#[tokio::test]
async fn stopping_an_hd_trial_preserves_a_dormant_preference_until_forgotten() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A2031").unwrap();
    ready_pair(&mut app, model);
    app.state.simulate(model);
    let saved = Some(crate::microphone::Mode::Stereo);
    app.remember_hd(saved)?;
    app.apply(&request("tryHD", 1).0, None, None).await?;
    for _ in 0..2 {
        app.apply(&request("tryHD", 0).0, None, None).await?;
    }
    app.apply_preferences();
    assert_eq!(app.state.remembered_hd, saved);
    assert!(app.state.due_hd(&mut true).is_none());
    app.apply(&request("hdMic", 0).0, None, None).await?;
    assert!(app.state.remembered_hd.is_none());
    Ok(())
}

#[tokio::test]
async fn hd_setup_saves_both_choices_or_neither() -> Result<()> {
    use crate::microphone::Mode;
    use std::fs;
    let Some(store) = control_saving::private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let key = ready_pair(&mut app, Model::lookup("A3048").unwrap()).preference_key();
    app.state.demo = false;
    app.state.microphone.demo(true);
    app.apply_preferences();

    let settings = store.join("preferences.json");
    fs::create_dir_all(&settings)?;
    assert!(app.confirm_hd(true, 4).is_err());
    assert_eq!(app.state.remembered_hd, None);
    assert_eq!(app.prefs.get(Some(&key)).hd_keep_on, None);
    assert!(app.state.hd_offer_standby);

    fs::remove_dir(&settings)?;
    // Older widgets can still enable HD without opting into standby.
    assert_eq!(app.confirm_hd(true, 2)?, Mode::Stereo);
    assert!(!app.state.hd_offer_standby);
    assert_eq!(app.prefs.get(Some(&key)).hd_keep_on, None);
    app.remember_hd(None)?;
    assert_eq!(app.confirm_hd(false, 3)?, Mode::Stereo);
    app.prefs = Preferences::load();
    app.prefs.ensure_loaded()?;
    app.apply_preferences();
    assert_eq!(app.state.remembered_hd, None);
    assert_eq!(app.prefs.get(Some(&key)).hd_keep_on, Some(false));
    assert!(!app.state.hd_offer_standby);
    Ok(())
}

#[tokio::test]
async fn hd_setup_requires_consent_for_standby_once_per_pair() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.microphone.demo(true);
    app.apply_preferences();
    let initial = serde_json::to_value(&app.state)?;
    assert_eq!(initial["hdMicKeepOn"], false);
    assert_eq!(initial["hdMicOfferStandby"], true);

    app.apply(&request("rememberHD", 4).0, None, None).await?;
    let enabled = serde_json::to_value(&app.state)?;
    assert_eq!(enabled["rememberedHD"], "stereo");
    assert_eq!(enabled["hdMicKeepOn"], true);
    assert_eq!(enabled["hdMicOfferStandby"], false);
    assert_eq!(enabled["hdMicDefault"], false);
    assert_eq!(enabled["hdMicDictation"], false);

    app.apply(&request("hdMicKeepOn", 0).0, None, None).await?;
    app.apply(&request("hdMic", 0).0, None, None).await?;
    // A second widget may still have the initial confirmation open.
    assert!(
        app.apply(&request("rememberHD", 4).0, None, None)
            .await
            .is_err()
    );
    app.apply(&request("rememberHD", 2).0, None, None).await?;
    let again = serde_json::to_value(&app.state)?;
    assert_eq!(again["hdMicKeepOn"], false);
    assert_eq!(again["hdMicOfferStandby"], false);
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
    miss_speech_start(&mut app).await?;
    app.state.microphone.demo(true);
    app.state
        .microphone
        .set(crate::microphone::Request::Enable, None)
        .await?;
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
fn speech_during_an_hd_call_leaves_playback_alone() -> Result<()> {
    pulse::isolated(speech_in_hd_call)
}

#[tokio::main(flavor = "current_thread")]
async fn speech_in_hd_call() -> Result<()> {
    use crate::microphone::Request as Hd;
    let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.control("conversation", 1, None).await?;
    app.state.microphone.demo(true);
    app.start_conversation("00:11:22:33:44:55".parse()?);
    let speech = |status| [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    std::fs::write("volume", "40000\n")?;
    app.state.duck = 25;
    app.conversation_event(&speech(1)).await;
    pulse::wait_for("16384").await?;
    // The call starts while the volume is lowered. The end of speech restores it.
    app.state.microphone.set(Hd::Enable, None).await?;
    app.conversation_event(&speech(2)).await;
    // An immediate end would cancel a change before the worker makes it.
    let settle = || tokio::time::sleep(Duration::from_millis(150));
    settle().await;
    assert_eq!(std::fs::read_to_string("volume")?, "16384\n");
    app.conversation_event(&speech(6)).await;
    pulse::wait_for("40000").await?;
    let written = std::fs::read_to_string("written")?;
    app.state.duck_resume = true;
    pulse::music_stream(false)?;
    for mode in 0..=2 {
        app.state.duck_mode = mode;
        app.conversation_event(&speech(1)).await;
        settle().await;
        app.conversation_event(&speech(6)).await;
        assert_eq!(std::fs::read_to_string("written")?, written, "mode {mode}");
        assert!(calls.try_recv().is_err(), "speech paused the call's audio");
    }
    // Speech changes playback again once capture ends.
    app.state.microphone.set(Hd::Off, None).await?;
    app.conversation_event(&speech(1)).await;
    assert_eq!(calls.try_recv()?, "Pause");
    Ok(())
}

fn fail_hd_opt_out(app: &mut App<'_>, store: &std::path::Path) -> Result<String> {
    use crate::microphone::Mode;
    use std::fs;
    let first = ready_pair(app, Model::lookup("A3048").unwrap()).preference_key();
    app.state.demo = false;
    app.remember_hd(Some(Mode::Stereo))?;
    app.state.microphone.demo(true);
    app.keep_microphone_on(1)?;
    app.default_input(1)?;
    app.dictation(1)?;

    // Block the opt-out write, then restore the file with the old HD permission.
    let settings = store.join("preferences.json");
    let backup = store.join("backup");
    fs::rename(&settings, &backup)?;
    fs::create_dir(&settings)?;
    assert!(app.remember_hd(None).is_err());
    assert!(app.keep_microphone_on(0).is_err());
    assert!(app.keep_microphone_on(1).is_err());
    assert_eq!(app.prefs.get(Some(&first)).hd_keep_on, Some(false));
    assert!(app.default_input(0).is_err());
    assert!(app.default_input(1).is_err());
    assert!(!app.prefs.get(Some(&first)).hd_default);
    assert!(app.dictation(0).is_err());
    assert!(app.dictation(1).is_err());
    assert!(!app.prefs.get(Some(&first)).hd_dictation);
    fs::remove_dir(&settings)?;
    fs::rename(backup, settings)?;
    assert!(app.prefs.hd_opt_out_unsaved(&first));
    Ok(first)
}

fn assert_hd_off(saved: &Preferences, pair: &str) {
    let device = saved.get(Some(pair));
    assert_eq!(device.remembered_hd, None);
    assert_eq!(device.hd_keep_on, Some(false));
    assert_eq!((device.hd_default, device.hd_dictation), (false, false));
}

#[tokio::test]
async fn forgetting_another_pair_preserves_an_unsaved_hd_opt_out() -> Result<()> {
    let Some(store) = control_saving::private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let first = fail_hd_opt_out(&mut app, &store)?;

    let other = "00:11:22:33:44:55";
    app.state.pairs[0].id = other.into();
    app.state.current = Some(other.into());
    app.apply_preferences();
    let mut forget = request("forgetPair", 0).0;
    forget.text = Some(other.into());
    app.erase_pair(&forget, None).await?;
    assert_eq!(app.prefs.get(Some(&first)).remembered_hd, None);
    let saved = Preferences::load();
    saved.ensure_loaded()?;
    assert_hd_off(&saved, &first);
    Ok(())
}

#[tokio::test]
async fn forgetting_another_pair_preserves_an_unsaved_standby_opt_out_for_a_new_pair() -> Result<()>
{
    use std::fs;
    let Some(store) = control_saving::private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let first = ready_pair(&mut app, Model::lookup("A3048").unwrap()).preference_key();
    app.state.demo = false;
    app.state.microphone.demo(true);
    app.initialize_hd();

    // Block the first write for this pair, which has no entry in the settings file yet.
    let settings = store.join("preferences.json");
    fs::create_dir_all(&settings)?;
    assert!(app.keep_microphone_on(0).is_err());
    assert_eq!(app.prefs.get(Some(&first)).hd_keep_on, Some(false));
    assert!(!app.state.hd_offer_standby);
    fs::remove_dir(&settings)?;

    let other = "00:11:22:33:44:55";
    app.state.pairs[0].id = other.into();
    app.state.current = Some(other.into());
    app.apply_preferences();
    let mut forget = request("forgetPair", 0).0;
    forget.text = Some(other.into());
    app.erase_pair(&forget, None).await?;

    let saved = Preferences::load();
    saved.ensure_loaded()?;
    let saved_pair = saved.get(Some(&first));
    assert_eq!(saved_pair.hd_keep_on, Some(false));
    assert_eq!(
        saved_pair.remembered_hd,
        Some(crate::microphone::Mode::Plain)
    );
    assert!(saved_pair.hd_default);
    app.prefs = saved;
    app.state.pairs[0].id = first.clone();
    app.state.current = Some(first);
    app.apply_preferences();
    assert!(!app.state.hd_offer_standby);
    Ok(())
}

#[tokio::test]
async fn removing_proximity_keys_saves_outstanding_hd_opt_outs() -> Result<()> {
    let Some(store) = control_saving::private_store().await? else {
        return Ok(());
    };
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let other = "00:11:22:33:44:55";
    app.prefs.pending_key_removals.insert(other.into());
    let first = fail_hd_opt_out(&mut app, &store)?;

    // The file changes while KWallet is still removing the other pair's keys.
    let mut disk = Preferences::load();
    disk.language = 2;
    disk.save()?;
    app.prefs.removed_keys(&[other.into()])?;

    let saved = Preferences::load();
    saved.ensure_loaded()?;
    assert!(saved.pending_key_removals.is_empty());
    assert_eq!(saved.language, 2);
    assert_hd_off(&saved, &first);
    assert!(!app.prefs.hd_opt_out_unsaved(&first));
    Ok(())
}
