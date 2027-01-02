use crate::audio::{Conversation, ConversationPolicy, PausePolicy, Playback, Wear, mpris};
use anyhow::{Context, Result};
use std::fs;
use tokio::time::{Duration, sleep, timeout};

mod pulse;
use pulse::wait_for;

#[test]
fn volume_stays_low_while_the_airpods_hold_a_long_conversation() -> Result<()> {
    pulse::isolated(long_conversation)
}

// The mixer can publish a level before its process exits. Advancing the clock
// then would time out the write. A pending-start cancellation leaves an active
// fade alone, and the worker cannot dequeue it until the write has finished.
async fn wait_for_write(worker: &Conversation, level: &str) -> Result<()> {
    wait_for(level).await?;
    worker.cancel_pending().await;
    let queue = &worker.updates;
    let drained = queue.reserve_many(queue.max_capacity());
    drop(timeout(Duration::from_secs(3), drained).await??);
    Ok(())
}

// Let time pass for the worker without waiting for it or hurrying the mixer.
async fn skip(time: Duration) {
    tokio::time::pause();
    tokio::time::advance(time).await;
    tokio::time::resume();
    sleep(Duration::from_millis(500)).await;
}

#[tokio::main(flavor = "current_thread")]
async fn long_conversation() -> Result<()> {
    let policy = ConversationPolicy {
        mode: 1,
        volume: 25,
        resume: false,
    };
    fs::write("volume", "40000\n")?;
    let worker = Conversation::new("00:11:22:33:44:55".parse()?);
    let report = async |status| {
        if let Some(speech) = speech_report(policy, status) {
            worker.relative(speech.limit, speech.start).await;
        }
    };
    report(1).await;
    report(2).await;
    wait_for_write(&worker, "6000").await?;
    // AirPods send nothing more until the speech pauses or ends.
    skip(Duration::from_secs(120)).await;
    assert_eq!(fs::read_to_string("volume")?, "6000\n");
    for status in [3, 5, 3, 0x0b, 4, 8, 9] {
        report(status).await;
    }
    wait_for("40000").await.context("end of speech")?;

    // The end may never arrive. The volume must not stay low forever.
    report(1).await;
    wait_for_write(&worker, "10000").await?;
    skip(Duration::from_secs(300)).await;
    wait_for("40000").await.context("missing end of speech")?;
    worker.shutdown().await;
    Ok(())
}

#[test]
fn playback_resumes_when_the_airpods_report_the_end_of_a_long_conversation() -> Result<()> {
    pulse::isolated(long_speech_pause)
}

#[derive(Clone, Copy, Debug)]
enum LongPause {
    LaterReport,
    LostEnd,
    InferredEnd,
    EndBeforeRetry,
    Reinsertion,
    ManualPause,
}

#[tokio::main(flavor = "current_thread")]
async fn long_speech_pause() -> Result<()> {
    use LongPause::*;
    for (case, resumes) in [
        (LaterReport, true),
        (LostEnd, false),
        (InferredEnd, false),
        (EndBeforeRetry, true),
        (Reinsertion, false),
        (ManualPause, false),
    ] {
        let resumed = resumes_after(case)
            .await
            .with_context(|| format!("{case:?}"))?;
        assert_eq!(resumed, resumes, "{case:?}");
    }
    Ok(())
}

async fn resumes_after(case: LongPause) -> Result<bool> {
    let (mut daemon, player, bus, mut calls) = mpris::setup(true).await?;
    let pair = "00:11:22:33:44:55".parse()?;
    let worker = Conversation::new(pair);
    let mut playback = Playback::default();
    let policy = ConversationPolicy {
        mode: 2,
        volume: 0,
        resume: true,
    };
    let report = |status| speech_report(policy, status).context("missing speech report");
    fs::write("volume", "40000\n")?;
    pulse::music_stream(false)?;
    playback.conversation(&bus, &worker, report(1)?).await?;
    assert_eq!(calls.try_recv()?, "Pause");
    pulse::music_stream(true)?;
    match case {
        LongPause::LaterReport => {
            // The limit counts from the last report, not from the pause.
            skip(Duration::from_secs(200)).await;
            playback.conversation(&bus, &worker, report(3)?).await?;
            skip(Duration::from_secs(200)).await;
            playback.conversation(&bus, &worker, report(4)?).await?;
        }
        LongPause::LostEnd => {
            skip(Duration::from_secs(301)).await;
            playback.conversation(&bus, &worker, report(4)?).await?;
        }
        LongPause::InferredEnd | LongPause::EndBeforeRetry => {
            skip(Duration::from_secs(31)).await;
            retry_before_wear(&mut playback, matches!(case, LongPause::EndBeforeRetry));
            playback.end_speech(&bus, pair, true).await?;
        }
        LongPause::Reinsertion => {
            skip(Duration::from_secs(31)).await;
            let removed = Wear::Removed {
                before: 2,
                resume: true,
            };
            let reinserted = Wear::Reinserted {
                worn: 2,
                in_case: false,
            };
            for change in [removed, reinserted] {
                playback.wear(&bus, pair, change).await?;
            }
        }
        LongPause::ManualPause => {
            skip(Duration::from_secs(60)).await;
            let server = player.object_server();
            let transport = server
                .interface::<_, mpris::Transport>("/org/mpris/MediaPlayer2")
                .await?;
            for playing in [true, false] {
                let mut current = transport.get_mut().await;
                current.playing = playing;
                current
                    .playback_status_changed(transport.signal_emitter())
                    .await?;
            }
            sleep(Duration::from_millis(100)).await;
            playback.conversation(&bus, &worker, report(4)?).await?;
        }
    }
    let call = timeout(Duration::from_millis(500), calls.recv()).await;
    daemon.kill().await?;
    Ok(call.ok().flatten() == Some("Play"))
}

fn retry_before_wear(playback: &mut Playback, reported_end: bool) {
    playback.interrupt_conversation(Some(2));
    if reported_end {
        playback.interrupted_speech(6);
    }
    // The replacement channel also closes before the first wear report.
    playback.interrupt_conversation(None);
    let policy = PausePolicy {
        enabled: true,
        resume: true,
        last_only: false,
    };
    assert!(playback.settle_interrupted(2, policy));
}

fn speech_report(policy: ConversationPolicy, status: u8) -> Option<crate::audio::Speech> {
    let device = crate::Device {
        model: crate::Model::lookup("A3048"),
        ..Default::default()
    };
    let frame = [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, status];
    policy.speech(&device, &frame)
}
