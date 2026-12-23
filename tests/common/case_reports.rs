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
    // Each row starts with music playing. Only its last report may resume playback.
    for (resume, reports, expected) in [
        // The worn AirPod becomes primary before the other reaches the case.
        (
            1,
            &[[ear, ear], [out, ear], [ear, out], [ear, case]][..],
            &["Pause", "Play"][..],
        ),
        (
            1,
            &[[ear, ear], [out, ear], [out, out], [case, out], [case, ear]],
            &["Pause", "Play"],
        ),
        // Nobody is listening once the only worn AirPod is in the case.
        (1, &[[ear, case], [out, case], [case, case]], &["Pause"]),
        // Without an out-of-ear report, playback never has to stop.
        (1, &[[ear, ear], [ear, case]], &[]),
        (0, &[[ear, ear], [out, ear], [case, ear]], &["Pause"]),
        (0, &[[ear, ear], [ear, case]], &["Pause"]),
    ] {
        app.playback.cancel_resume();
        app.preference("resume", resume)?;
        transport.get_mut().await.playing = true;
        pulse::music_stream(false)?;
        let mut seen = Vec::new();
        for (step, positions) in reports.iter().enumerate() {
            report_positions(&mut app, *positions).await;
            while let Ok(Some(call)) = timeout(Duration::from_millis(150), calls.recv()).await {
                assert!(
                    call != "Play" || step == reports.len() - 1,
                    "early Play: {reports:?}"
                );
                pulse::music_stream(call == "Pause")?;
                seen.push(call);
            }
        }
        assert_eq!(seen, expected, "resume {resume}: {reports:?}");
    }
    Ok(())
}
