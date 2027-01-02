use super::*;
use std::fs;

async fn miss_speech_start(app: &mut App<'_>) -> Result<()> {
    let model = Model::lookup("A3048").unwrap();
    ready_pair(app, model);
    app.control("conversation", 1, None).await?;
    app.preference("duckMode", 1)?;
    app.preference("duck", 25)?;
    fs::write("volume", "40000\n")?;
    app.start_conversation("00:11:22:33:44:55".parse()?);
    fs::write("gone", "")?;
    app.conversation_event(&[4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 1])
        .await;
    timeout(Duration::from_secs(3), async {
        while !std::path::Path::new("observed-missing").exists() {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .context("worker did not observe the missing output")?;
    Ok(())
}

#[test]
fn only_a_control_channel_retry_keeps_a_missed_speech_start() -> Result<()> {
    pulse::isolated(missed_start_on_retry)
}

#[tokio::main(flavor = "current_thread")]
async fn missed_start_on_retry() -> Result<()> {
    let (_daemon, _player, bus, _) = mpris::setup(false).await?;
    let address = "00:11:22:33:44:55".parse()?;
    for change in ["retry", "skip", "end", "disconnect", "switch", "forget"] {
        let mut app = app(&bus);
        miss_speech_start(&mut app).await?;
        let pair = app.state.pairs[0].clone();
        if change == "skip" {
            app.control("stem", 1, None).await?;
            assert!(app.press(address, &[4, 0, 4, 0, 0x19, 0, 6, 1]).await);
        }
        if change == "disconnect" {
            assert!(!app.refresh_pairs(Ok(Some(vec![]))));
        }
        app.reset("unavailable");
        if change == "switch" {
            let mut other = Pair::simulated(1, Model::lookup("A3048").unwrap());
            other.connected = true;
            app.use_pairs(Some(vec![other, pair.clone()]));
        } else if change == "forget" {
            let (mut req, _) = request("forgetPair", 0);
            req.text = Some(pair.id.clone());
            app.erase_pair(&req, None).await?;
        }
        app.use_pairs(Some(vec![pair]));
        app.reset("sync");
        app.start_conversation(address);
        assert!(app.state.session.device.model.is_none());
        if change == "end" {
            app.conversation_event(&[4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 6])
                .await;
        }
        let worker = app.conversation.take().unwrap();
        if matches!(change, "retry" | "skip") {
            fs::remove_file("gone")?;
            pulse::wait_for("10000").await.context(change)?;
            worker.shutdown().await;
        } else {
            assert!(
                worker.finish().await?.is_none(),
                "{change} kept the missed start"
            );
            fs::remove_file("gone")?;
        }
        fs::remove_file("observed-missing")?;
    }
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
    fs::remove_file("gone")?;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(
        fs::read_to_string("volume")?,
        "40000\n",
        "deferred fade lowered the volume during HD recording"
    );
    if let Some(worker) = app.conversation.take() {
        worker.shutdown().await;
    }
    Ok(())
}

#[test]
fn continued_speech_before_identification_updates_a_missed_start() -> Result<()> {
    pulse::isolated(continued_speech_before_identification)
}

#[tokio::main(flavor = "current_thread")]
async fn continued_speech_before_identification() -> Result<()> {
    let (_daemon, _player, bus, _) = mpris::setup(false).await?;
    let address = "00:11:22:33:44:55".parse()?;
    let mut app = app(&bus);
    miss_speech_start(&mut app).await?;
    let pair = app.state.pairs[0].clone();
    app.reset("unavailable");
    app.use_pairs(Some(vec![pair]));
    app.reset("sync");
    app.start_conversation(address);
    assert!(app.state.session.device.model.is_none());
    app.conversation_event(&[4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 2])
        .await;
    // The channel closes again before the worker gets the continuation.
    app.reset("unavailable");
    app.start_conversation(address);
    fs::remove_file("gone")?;
    pulse::wait_for("6000")
        .await
        .context("continued speech before identification kept the initial level")?;
    if let Some(worker) = app.conversation.take() {
        worker.shutdown().await;
    }
    Ok(())
}
