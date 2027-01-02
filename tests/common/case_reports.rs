use super::*;
use Step::{Corked, MetadataFails, Notification, Playing, Refresh, Wear};

#[test]
fn hd_learns_that_both_are_out_before_playback_pauses() -> Result<()> {
    pulse::isolated(slow_pause)
}

#[tokio::main(flavor = "current_thread")]
async fn slow_pause() -> Result<()> {
    let (_daemon, _player, bus, _calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.preference("pause", 1)?;
    std::fs::write("volume", "40000\n")?;
    pulse::music_stream(false)?;
    report_positions(&mut app, [EAR, EAR]).await;
    let unworn = app.state.microphone.unworn.subscribe();
    // An audio request can time out while the mixer is still answering.
    std::fs::write("hold-read", "")?;
    let removal = report_positions(&mut app, [OUT, OUT]);
    assert!(timeout(Duration::from_millis(300), removal).await.is_err());
    assert!(std::fs::exists("held-read")?);
    assert!(*unworn.borrow());
    std::fs::remove_file("hold-read")?;
    Ok(())
}

#[test]
fn an_airpod_put_in_its_case_lets_the_worn_one_resume() -> Result<()> {
    pulse::isolated(case_reports)
}

#[tokio::main(flavor = "current_thread")]
async fn case_reports() -> Result<()> {
    let (_daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    std::fs::write("volume", "40000\n")?;
    let transport = mpris_checks::transport(&player).await?;
    let [ear, out, case] = [EAR, OUT, CASE];
    // Each row starts with music playing and names the report that causes each call.
    for (over_ear, resume, reports, expected) in [
        // The worn AirPod becomes primary before the other reaches the case.
        (
            false,
            1,
            &[[ear, ear], [out, ear], [ear, out], [ear, case]][..],
            &[(1, "Pause"), (3, "Play")][..],
        ),
        (
            false,
            1,
            &[[ear, ear], [out, ear], [out, out], [case, out], [case, ear]],
            &[(1, "Pause"), (4, "Play")],
        ),
        // Nobody is listening once the only worn AirPod is in the case.
        (
            false,
            1,
            &[[ear, case], [out, case], [case, case]],
            &[(1, "Pause")],
        ),
        // Without an out-of-ear report, playback never has to stop.
        (false, 1, &[[ear, ear], [ear, case]], &[]),
        (
            false,
            0,
            &[[ear, ear], [out, ear], [case, ear]],
            &[(1, "Pause")],
        ),
        (false, 0, &[[ear, ear], [ear, case]], &[(1, "Pause")]),
        // Over-ear models have no second AirPod to put away.
        (
            true,
            1,
            &[[ear, ear], [out, ear], [case, ear]],
            &[(1, "Pause")],
        ),
    ] {
        app.playback.cancel_resume();
        app.state.session.device.worn = None;
        app.state.session.device.positions = None;
        app.state.session.device.headphones = over_ear;
        app.preference("resume", resume)?;
        transport.get_mut().await.playing = true;
        pulse::music_stream(false)?;
        let mut seen = Vec::new();
        for (step, positions) in reports.iter().enumerate() {
            report_positions(&mut app, *positions).await;
            while let Ok(Some(call)) = timeout(Duration::from_millis(150), calls.recv()).await {
                pulse::music_stream(call == "Pause")?;
                seen.push((step, call));
            }
        }
        assert_eq!(
            seen, expected,
            "over-ear {over_ear}, resume {resume}: {reports:?}"
        );
    }
    Ok(())
}

enum Step {
    Wear(u8, u8),
    /// The player starts or stops without sending a signal.
    Playing(bool),
    /// The mixer reports the stream as stopped, or still running.
    Corked(bool),
    /// Another app plays a sound on the AirPods while the player is paused.
    Notification,
    MetadataFails(bool),
    /// The user chooses Refresh controls, which clears every Reading.
    Refresh,
}

const EAR: u8 = 0;
const OUT: u8 = 1;
const CASE: u8 = 2;
const DISCONNECTED: u8 = 3;

type Calls = &'static [(usize, &'static str)];

// Each row starts after taking one AirPod out has paused the player.
// It names the step that causes each later call.
const TICKET_ROWS: &[(&str, &[Step], Calls)] = &[
    (
        "the stream stops late, the roles swap, then the AirPod returns to the ear",
        &[
            Corked(false),
            Wear(CASE, EAR),
            Corked(true),
            Wear(EAR, CASE),
            Wear(EAR, EAR),
        ],
        &[(4, "Play")],
    ),
    (
        "a notification plays during the case attempt, then the AirPod returns to the ear",
        &[Notification, Wear(CASE, EAR), Corked(true), Wear(EAR, EAR)],
        &[(3, "Play")],
    ),
    (
        "refreshed in the case after a notification, then the AirPod returns to the ear",
        &[
            Notification,
            Wear(CASE, EAR),
            Corked(true),
            Refresh,
            Wear(CASE, EAR),
            Wear(EAR, CASE),
            Wear(EAR, EAR),
        ],
        &[(6, "Play")],
    ),
    (
        "the lid closes and opens after a notification, then the AirPod returns to the ear",
        &[
            Notification,
            Wear(CASE, EAR),
            Corked(true),
            Wear(DISCONNECTED, EAR),
            Wear(CASE, EAR),
            Wear(EAR, EAR),
        ],
        &[(5, "Play")],
    ),
    (
        "refreshed before the AirPod goes in the case",
        &[Refresh, Wear(OUT, EAR), Wear(CASE, EAR)],
        &[(2, "Play")],
    ),
    (
        "refreshed while the AirPod goes in the case",
        &[Refresh, Wear(CASE, EAR)],
        &[(1, "Play")],
    ),
    (
        "played by hand before the case, then paused by hand",
        &[
            Playing(true),
            Wear(CASE, EAR),
            Playing(false),
            Wear(EAR, EAR),
        ],
        &[],
    ),
    (
        "played by hand before the ear, then paused by hand",
        &[
            Playing(true),
            Wear(EAR, EAR),
            Playing(false),
            Wear(OUT, EAR),
            Wear(EAR, EAR),
        ],
        &[],
    ),
    (
        "blocked in ear, so a later removal has nothing to resume",
        &[
            Corked(false),
            Wear(EAR, EAR),
            Corked(true),
            Wear(OUT, EAR),
            Wear(EAR, EAR),
        ],
        &[],
    ),
    (
        "the player fails to identify the track in the case, then recovers",
        &[
            MetadataFails(true),
            Wear(CASE, EAR),
            MetadataFails(false),
            Wear(EAR, EAR),
        ],
        &[],
    ),
    (
        "a second pause without a track replaces the first",
        &[
            Playing(true),
            MetadataFails(true),
            Wear(OUT, OUT),
            MetadataFails(false),
            Corked(true),
            Wear(CASE, OUT),
            Wear(CASE, EAR),
        ],
        &[(2, "Pause")],
    ),
];

#[test]
fn a_pause_ticket_outlives_only_a_blocked_attempt_in_the_case() -> Result<()> {
    pulse::isolated(ticket_steps)
}

#[tokio::main(flavor = "current_thread")]
async fn ticket_steps() -> Result<()> {
    let (_daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    std::fs::write("volume", "40000\n")?;
    app.preference("resume", 1)?;
    let transport = mpris_checks::transport(&player).await?;
    for (name, steps, expected) in TICKET_ROWS {
        app.playback.cancel_resume();
        app.state.session.device.worn = None;
        app.state.session.device.positions = None;
        let mut state = transport.get_mut().await;
        (state.playing, state.metadata_error) = (true, false);
        drop(state);
        pulse::music_stream(false)?;
        report_positions(&mut app, [EAR, EAR]).await;
        report_positions(&mut app, [OUT, EAR]).await;
        assert_eq!(calls.try_recv()?, "Pause", "{name}");
        pulse::music_stream(true)?;
        let mut seen = Vec::new();
        for (index, step) in steps.iter().enumerate() {
            match *step {
                Wear(primary, secondary) => report_positions(&mut app, [primary, secondary]).await,
                Playing(playing) => {
                    transport.get_mut().await.playing = playing;
                    pulse::music_stream(!playing)?;
                }
                Corked(corked) => pulse::music_stream(corked)?,
                Notification => {
                    let music = std::fs::read_to_string("streams")?;
                    let sound = r#",{"index":8,"sink":42,"corked":false}]"#;
                    std::fs::write(
                        "streams",
                        music.trim_end().trim_end_matches(']').to_owned() + sound + "\n",
                    )?;
                }
                MetadataFails(fails) => transport.get_mut().await.metadata_error = fails,
                Refresh => {
                    app.restore.refreshing = app.state.current.clone();
                    app.reset("unavailable");
                    app.reset("sync");
                }
            }
            while let Ok(Some(call)) = timeout(Duration::from_millis(150), calls.recv()).await {
                seen.push((index, call));
            }
        }
        assert_eq!(seen, *expected, "{name}");
    }
    Ok(())
}

#[test]
fn speech_resume_survives_inserting_the_second_airpod() -> Result<()> {
    pulse::isolated(speech_resume)
}

#[tokio::main(flavor = "current_thread")]
async fn speech_resume() -> Result<()> {
    for insert_second in [false, true] {
        let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.preference("duckMode", 2)?;
        app.preference("duckResume", 1)?;
        app.control("conversation", 1, None).await?;
        std::fs::write("volume", "40000\n")?;
        pulse::music_stream(false)?;
        app.start_conversation("00:11:22:33:44:55".parse()?);
        report_positions(&mut app, [0, 1]).await;
        assert_eq!(app.state.session.device.worn, Some(1));

        let speech = |status| [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
        app.conversation_event(&speech(1)).await;
        assert_eq!(calls.try_recv()?, "Pause");
        pulse::music_stream(true)?;
        report_positions(&mut app, if insert_second { [0, 0] } else { [0, 1] }).await;
        assert_eq!(
            app.state.session.device.worn,
            Some(if insert_second { 2 } else { 1 })
        );
        assert!(
            calls.try_recv().is_err(),
            "unexpected playback before end of speech"
        );
        app.conversation_event(&speech(6)).await;
        let result = timeout(Duration::from_millis(500), calls.recv())
            .await
            .ok()
            .flatten();
        assert_eq!(
            result,
            Some("Play"),
            "second AirPod inserted: {insert_second}"
        );
    }
    Ok(())
}

#[test]
fn speech_ending_during_identification_cancels_the_missed_start() -> Result<()> {
    pulse::isolated(end_on_new_channel)
}

#[tokio::main(flavor = "current_thread")]
async fn end_on_new_channel() -> Result<()> {
    let (_daemon, _player, bus, _) = mpris::setup(false).await?;
    let mut app = app(&bus);
    miss_speech_start(&mut app).await?;
    app.reset("unavailable");
    app.reset("sync");
    app.start_conversation("00:11:22:33:44:55".parse()?);
    assert!(app.state.session.device.model.is_none());
    app.conversation_event(&[4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 6])
        .await;
    std::fs::remove_file("gone")?;
    tokio::time::sleep(std::time::Duration::from_millis(900)).await;
    assert_eq!(std::fs::read_to_string("volume")?, "40000\n");
    app.conversation.take().unwrap().shutdown().await;
    Ok(())
}

#[test]
fn speech_before_identification_keeps_only_an_unexpired_pause() -> Result<()> {
    pulse::isolated(early_speech)
}

#[tokio::main(flavor = "current_thread")]
async fn early_speech() -> Result<()> {
    let speech = |status| [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    for (seconds, expected) in [(200, Some("Play")), (301, None)] {
        let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.preference("duckMode", 2)?;
        app.preference("duckResume", 1)?;
        std::fs::write("volume", "40000\n")?;
        pulse::music_stream(false)?;
        let pair = "00:11:22:33:44:55".parse()?;
        app.start_conversation(pair);
        report_positions(&mut app, [EAR, EAR]).await;
        app.conversation_event(&speech(1)).await;
        assert_eq!(calls.try_recv()?, "Pause");
        pulse::music_stream(true)?;

        // Both updates are needed to stay within five minutes of the last speech.
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(seconds)).await;
        app.reset("unavailable");
        app.start_conversation(pair);
        app.conversation_event(&speech(3)).await;
        report_positions(&mut app, [EAR, EAR]).await;
        tokio::time::advance(Duration::from_secs(200)).await;
        app.conversation_event(&speech(2)).await;
        tokio::time::advance(Duration::from_secs(200)).await;
        tokio::time::resume();

        assert!(calls.try_recv().is_err());
        app.conversation_event(&speech(6)).await;
        let call = timeout(Duration::from_millis(500), calls.recv()).await;
        assert_eq!(call.ok().flatten(), expected, "first update at {seconds}s");
    }
    Ok(())
}

#[test]
fn speech_after_a_removal_keeps_the_automatic_resume() -> Result<()> {
    pulse::isolated(speech_after_removal)
}

#[tokio::main(flavor = "current_thread")]
async fn speech_after_removal() -> Result<()> {
    let (_daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.control("conversation", 1, None).await?;
    std::fs::write("volume", "40000\n")?;
    app.start_conversation("00:11:22:33:44:55".parse()?);
    let transport = mpris_checks::transport(&player).await?;
    let speech = |status| [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    // Playing by hand before speaking makes the pause for speech the newer one.
    for (mode, played, expected) in [
        (0, false, &[("reinsertion", "Play")][..]),
        (2, false, &[("reinsertion", "Play")]),
        (2, true, &[("speech", "Pause")]),
    ] {
        app.preference("duckMode", mode)?;
        app.preference("duck", 25)?;
        app.state.session.device.worn = None;
        transport.get_mut().await.playing = true;
        pulse::music_stream(false)?;
        report_positions(&mut app, [EAR, EAR]).await;
        report_positions(&mut app, [OUT, EAR]).await;
        assert_eq!(calls.try_recv()?, "Pause");
        transport.get_mut().await.playing = played;
        pulse::music_stream(!played)?;
        app.conversation_event(&speech(1)).await;
        pulse::music_stream(true)?;
        let mut seen = Vec::new();
        for step in ["speech", "reinsertion"] {
            if step == "speech" {
                app.conversation_event(&speech(6)).await;
            } else {
                report_positions(&mut app, [EAR, EAR]).await;
            }
            while let Ok(Some(call)) = timeout(Duration::from_millis(150), calls.recv()).await {
                seen.push((step, call));
            }
        }
        assert_eq!(seen, expected, "mode {mode}, played by hand: {played}");
    }
    Ok(())
}

#[test]
fn taking_an_airpod_out_while_speaking_keeps_the_automatic_resume() -> Result<()> {
    pulse::isolated(removal_after_speech)
}

/// The control channel closes and the next one starts with these speech reports.
async fn reopen_channel(app: &mut App<'_>, early: &[u8]) {
    let model = app.state.session.device.model;
    app.reset("unavailable");
    app.start_conversation("00:11:22:33:44:55".parse().unwrap());
    // Speech can be reported before or after the model.
    if early == [6] {
        app.state.session.device.model = model;
    }
    for status in early {
        app.conversation_event(&[4, 0, 4, 0, 0x4b, 0, 2, 0, 1, *status])
            .await;
    }
    app.state.session.device.model = model;
}

/// Returns the calls after the speech and after both AirPods are back in ear.
async fn speech_and_removal(
    app: &mut App<'_>,
    calls: &mut mpsc::Receiver<&'static str>,
    out: [u8; 2],
    next_channel: Option<&[u8]>,
) -> Result<[Option<&'static str>; 2]> {
    let speech = |status| [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    pulse::music_stream(false)?;
    report_positions(app, [EAR, EAR]).await;
    app.conversation_event(&speech(1)).await;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    if let Some(reports) = next_channel {
        reopen_channel(app, reports).await;
    }
    report_positions(app, out).await;
    // The end can be lost with the channel, or already reported.
    if matches!(next_channel, None | Some([1])) {
        let early = timeout(Duration::from_millis(50), calls.recv()).await;
        assert!(early.is_err(), "resumed during the conversation");
        app.conversation_event(&speech(6)).await;
    }
    let after_speech = timeout(Duration::from_millis(150), calls.recv()).await;
    report_positions(app, [EAR, EAR]).await;
    let after_return = timeout(Duration::from_millis(150), calls.recv()).await;
    let resumed = [after_speech, after_return].map(|call| call.ok().flatten());
    if resumed != [None, None] {
        pulse::music_stream(false)?;
        app.conversation_event(&speech(1)).await;
        assert_eq!(calls.try_recv(), Ok("Pause"), "the next conversation");
    }
    Ok(resumed)
}

#[tokio::main(flavor = "current_thread")]
async fn removal_after_speech() -> Result<()> {
    let (_daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    ready_pair(&mut app, model);
    app.control("conversation", 1, None).await?;
    app.preference("duckMode", 2)?;
    std::fs::write("volume", "40000\n")?;
    app.start_conversation("00:11:22:33:44:55".parse()?);
    let transport = mpris_checks::transport(&player).await?;
    let speech = |status| [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    const PLAY: Option<&str> = Some("Play");
    // Speech pauses the player, then an AirPod comes out, the speech ends and it goes back in.
    // The outcome is the same if the control channel closes before the removal is reported,
    // even if the next channel starts with the end of the speech.
    for (pause, last_only, resume, duck_resume, out, expected) in [
        (1, 0, 1, 1, [OUT, EAR], [None, PLAY]),
        (1, 0, 1, 1, [OUT, OUT], [None, PLAY]),
        // An AirPod in its case does not hold back the other one.
        (1, 0, 1, 1, [EAR, CASE], [PLAY, None]),
        // Each resume option covers only its own pause.
        (1, 0, 0, 1, [OUT, EAR], [None, None]),
        (1, 0, 1, 0, [OUT, EAR], [None, None]),
        // Auto Pause ignores these removals, so the conversation goes on in the other ear.
        (1, 1, 1, 1, [OUT, EAR], [PLAY, None]),
        (0, 0, 1, 1, [OUT, EAR], [PLAY, None]),
        (0, 0, 1, 1, [OUT, OUT], [None, None]),
    ] {
        for (key, value) in [
            // The options of Auto Pause can only change while it is on.
            ("pause", 1),
            ("pauseLast", last_only),
            ("resume", resume),
            ("pause", pause),
            ("duckResume", duck_resume),
        ] {
            app.preference(key, value)?;
        }
        for next_channel in [None, Some(&[][..]), Some(&[1]), Some(&[6]), Some(&[1, 6])] {
            ready_pair(&mut app, model);
            app.playback = Default::default();
            transport.get_mut().await.playing = true;
            let seen = speech_and_removal(&mut app, &mut calls, out, next_channel).await?;
            assert_eq!(
                seen, expected,
                "pause {pause}, last only {last_only}, resume {resume}/{duck_resume}, {out:?}, \
                 next channel {next_channel:?}"
            );
        }
    }

    // Putting the AirPod back resumes during the conversation. A repeated start is not a new one.
    app.preference("pause", 1)?;
    app.playback = Default::default();
    transport.get_mut().await.playing = true;
    pulse::music_stream(false)?;
    app.conversation_event(&speech(1)).await;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    report_positions(&mut app, [OUT, EAR]).await;
    report_positions(&mut app, [EAR, EAR]).await;
    let call = timeout(Duration::from_millis(500), calls.recv()).await;
    assert_eq!(call.ok().flatten(), PLAY);
    pulse::music_stream(false)?;
    app.conversation_event(&speech(1)).await;
    assert!(calls.try_recv().is_err(), "one conversation paused twice");
    Ok(())
}

#[test]
fn a_manual_pause_during_the_speech_checks_ends_the_ticket() -> Result<()> {
    pulse::isolated(manual_pause)
}

#[tokio::main(flavor = "current_thread")]
async fn manual_pause() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    // Only status reads after the reset below count.
    static READS: AtomicUsize = AtomicUsize::new(2);
    static PLAYING: tokio::sync::Notify = tokio::sync::Notify::const_new();
    let (_daemon, player, bus, mut calls) = mpris::setup_with_status(true, || {
        if READS.fetch_add(1, Ordering::Relaxed) == 1 {
            PLAYING.notify_one();
        }
    })
    .await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.control("conversation", 1, None).await?;
    app.preference("duckMode", 2)?;
    std::fs::write("volume", "40000\n")?;
    pulse::music_stream(false)?;
    app.start_conversation("00:11:22:33:44:55".parse()?);
    let transport = mpris_checks::transport(&player).await?;
    report_positions(&mut app, [EAR, EAR]).await;
    report_positions(&mut app, [OUT, EAR]).await;
    assert_eq!(calls.try_recv()?, "Pause");

    // The player starts again without a signal, then the user pauses it by hand
    // while the pause for speech is still checking the output.
    transport.get_mut().await.playing = true;
    READS.store(0, Ordering::Relaxed);
    {
        let speech = [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 1];
        let mut event = std::pin::pin!(app.conversation_event(&speech));
        tokio::select! {
            biased;
            _ = PLAYING.notified() => {}
            _ = &mut event => panic!("missing status check"),
        }
        let mut player = transport.get_mut().await;
        player.playing = false;
        player
            .playback_status_changed(transport.signal_emitter())
            .await?;
        drop(player);
        event.await;
    }
    pulse::music_stream(true)?;
    report_positions(&mut app, [EAR, EAR]).await;
    let call = timeout(Duration::from_millis(150), calls.recv()).await;
    assert!(call.is_err(), "manual pause overridden: {call:?}");
    Ok(())
}

/// Another player whose stream closes as soon as it reports Playing.
struct ShortSound;
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl ShortSound {
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        pulse::music_stream(true).unwrap();
        "Playing"
    }
}

#[test]
fn another_player_that_stops_by_itself_keeps_the_ticket() -> Result<()> {
    pulse::isolated(short_sound)
}

#[tokio::main(flavor = "current_thread")]
async fn short_sound() -> Result<()> {
    let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let path = "/org/mpris/MediaPlayer2";
    let entry = "com.example.Sound";
    bus.object_server()
        .at(path, mpris::Desktop { entry })
        .await?;
    bus.object_server().at(path, ShortSound).await?;
    bus.request_name("org.mpris.MediaPlayer2.Sound").await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.preference("resume", 1)?;
    std::fs::write("volume", "40000\n")?;
    pulse::music_stream(false)?;
    report_positions(&mut app, [EAR, EAR]).await;
    report_positions(&mut app, [OUT, EAR]).await;
    assert_eq!(calls.try_recv()?, "Pause");

    let inputs = serde_json::json!([
        {"index":7,"sink":42,"corked":true,
            "properties":{"pipewire.access.portal.app_id":"com.example.Music"}},
        {"index":8,"sink":42,"corked":false,
            "properties":{"pipewire.access.portal.app_id":entry}},
    ]);
    std::fs::write("streams", format!("{inputs}\n"))?;
    report_positions(&mut app, [OUT, OUT]).await;
    let streams = std::fs::read_to_string("streams")?;
    assert!(!streams.contains(entry), "the other player was not checked");
    report_positions(&mut app, [EAR, EAR]).await;
    let call = timeout(Duration::from_millis(500), calls.recv()).await;
    assert_eq!(call.ok().flatten(), Some("Play"));
    Ok(())
}
