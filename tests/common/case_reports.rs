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
    let transport = player
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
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
    let transport = player
        .object_server()
        .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
        .await?;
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
