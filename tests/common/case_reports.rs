use super::*;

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
    let [ear, out, case] = [0, 1, 2];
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

#[test]
fn a_blocked_resume_in_the_case_can_still_happen_in_ear() -> Result<()> {
    pulse::isolated(blocked_in_case)
}

#[tokio::main(flavor = "current_thread")]
async fn blocked_in_case() -> Result<()> {
    let (_daemon, _player, bus, mut calls) = mpris::setup(true).await?;
    let mut app = app(&bus);
    ready_pair(&mut app, Model::lookup("A3048").unwrap());
    std::fs::write("volume", "40000\n")?;
    app.preference("resume", 1)?;
    let [ear, out, case] = [0, 1, 2];
    pulse::music_stream(false)?;
    report_positions(&mut app, [ear, ear]).await;
    report_positions(&mut app, [out, ear]).await;
    assert_eq!(calls.try_recv()?, "Pause");
    // The player has not stopped its stream yet, so the route check fails.
    report_positions(&mut app, [case, ear]).await;
    pulse::music_stream(true)?;
    // Only a move may start playback, so the same positions change nothing.
    report_positions(&mut app, [case, ear]).await;
    let early = timeout(Duration::from_millis(150), calls.recv()).await;
    assert!(early.is_err(), "resumed without a move: {early:?}");
    report_positions(&mut app, [ear, ear]).await;
    assert_eq!(
        timeout(Duration::from_secs(1), calls.recv()).await?,
        Some("Play")
    );
    Ok(())
}
