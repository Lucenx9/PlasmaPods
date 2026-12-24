use super::*;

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
