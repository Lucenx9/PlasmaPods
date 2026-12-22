use super::*;

#[test]
fn a_failed_read_after_an_audio_command_keeps_the_volume() -> Result<()> {
    pulse::isolated(failed_audio_readback)
}

#[tokio::main(flavor = "current_thread")]
async fn failed_audio_readback() -> Result<()> {
    let (_daemon, _player, bus, _) = mpris::setup(false).await?;
    let mut app = app(&bus);
    let pair = "00:11:22:33:44:55".parse()?;
    std::fs::write("volume", "32768\n")?;
    app.read_back_audio(pair).await;
    assert_eq!(app.state.volume, Some(50));
    // The monitor sends no update when the command left the output unchanged.
    std::fs::write("fail-read", "")?;
    app.read_back_audio(pair).await;
    assert!(std::fs::exists("failed")?);
    assert_eq!(app.state.volume, Some(50));
    // If the monitor never saw this output, it does not report the loss.
    std::fs::write("gone", "")?;
    app.read_back_audio(pair).await;
    assert_eq!(app.state.volume, None);
    Ok(())
}
