mod recording;

use super::*;
use crate::microphone::{Microphone, Mode, START, STOP, Worker, tests::Radio};

#[tokio::test]
async fn hd_trial_ignores_saved_input_and_standby_settings() -> Result<()> {
    let radio = Radio::default();
    let mut mic = Microphone {
        default_input: true,
        dictation: true,
        ..Default::default()
    };
    mic.keep_on(true);
    mic.available(&radio, true).await?;
    mic.offer_trial();
    assert!(mic.input().recover);
    mic.set(crate::microphone::Request::Trial { dictation: false }, None)
        .await?;
    let (demand, _) = watch::channel(None);
    let mut capture = Capture::new("Test".into(), Some(demand), &mic);
    capture.active = true;
    assert!(capture.instance.is_none());
    assert!(!capture.can_hold());
    let state = serde_json::to_value(&mic)?;
    for key in ["hdMicDefault", "hdMicKeepOn", "hdMicDictation"] {
        assert!(state.get(key).is_none());
    }
    mic.advance(Phase::NoAudio, &radio).await;
    assert_eq!(serde_json::to_value(&mic)?["hdMicError"], "noAudio");
    mic.set(crate::microphone::Request::Trial { dictation: true }, None)
        .await?;
    assert!(serde_json::to_value(&mic)?.get("hdMicError").is_none());
    mic.available(&radio, false).await?;
    assert!(serde_json::to_value(&mic)?.get("hdMicTrial").is_none());
    Ok(())
}

async fn expect_phase(mic: &mut Microphone, radio: &Radio, expected: Phase) -> Result<()> {
    let phase = timeout(Duration::from_secs(4), mic.changed()).await?;
    mic.advance(phase, radio).await;
    assert_eq!(phase, expected, "{}", serde_json::to_value(&*mic)?);
    Ok(())
}

async fn successful_call(mic: &mut Microphone, radio: &Radio) -> Result<()> {
    let mut reader = consumer(48000).await?;
    expect_phase(mic, radio, Phase::Starting).await?;
    let voice = stream(mic.worker.as_ref().unwrap().input.clone(), 40);
    expect_phase(mic, radio, Phase::Active).await?;
    capture(&mut reader).await?;
    reader.kill().await?;
    voice.abort();
    expect_phase(mic, radio, Phase::Ready).await?;
    let stats = &serde_json::to_value(&*mic)?["hdMicStats"];
    assert!(stats["aacUnits"].as_u64().unwrap() > 0);
    Ok(())
}

async fn after_call(radio: &Radio) -> Result<Microphone> {
    let mut mic = armed(radio).await?;
    successful_call(&mut mic, radio).await?;
    Ok(mic)
}

async fn armed(radio: &Radio) -> Result<Microphone> {
    let mut mic = Microphone {
        phase: Some(Phase::Opening),
        session_mode: Some(Mode::Plain),
        ..Default::default()
    };
    mic.worker = Some(Worker::new("AirPods".into(), None, true, &mic));
    expect_phase(&mut mic, radio, Phase::Ready).await?;
    Ok(mic)
}

#[tokio::test]
async fn standby_ends_on_removal_or_shutdown() -> Result<()> {
    let radio = Radio::default();
    let (mut mic, _packets) = crate::microphone::tests::armed();
    mic.keep_on(true);
    mic.playing(true);
    let (demand, _request) = watch::channel(None);
    let mut capture = Capture::new("AirPods".into(), Some(demand), &mic);
    assert!(!capture.can_hold()); // A reader left before the first block.
    capture.active = true;
    assert!(capture.can_hold());
    mic.advance(Phase::Starting, &radio).await;
    mic.advance(Phase::Active, &radio).await;
    mic.advance(Phase::Standby, &radio).await;
    let (_tx, mut packets) = mpsc::channel(1);
    let (_open, mut states) = mpsc::channel(1);
    mic.report_worn(Some(0));
    let resume = capture.wait_for_reader(&mut states, &mut packets);
    assert!(!timeout(Duration::from_secs(1), resume).await??);
    mic.stop(&radio).await;
    assert_eq!(*radio.sent.borrow(), [START, STOP]);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn standby_ends_after_a_minute_playback_or_opt_out() {
    for (playing, opt_out, expected) in [
        (false, None, 60),
        (true, None, 75),
        (true, Some(10), 10),
        (true, Some(70), 70),
    ] {
        let mic = Microphone::default();
        mic.keep_on(true);
        mic.playing(playing);
        let mut state = mic.standby.subscribe();
        let before = tokio::time::Instant::now();
        let stop = async {
            sleep(Duration::from_secs(opt_out.unwrap_or(75))).await;
            if opt_out.is_some() {
                mic.keep_on(false);
            } else {
                mic.playing(false);
            }
        };
        let wait = async {
            timeout(Duration::from_secs(80), standby_expired(&mut state))
                .await
                .unwrap();
            assert_eq!(before.elapsed(), Duration::from_secs(expected));
        };
        tokio::join!(wait, stop);
    }
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn recordings_share_one_start_and_reopen_within_100_ms() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = armed(&radio).await?;
    mic.keep_on(true);
    for (call, rate) in [48000, 48000, 16000].into_iter().enumerate() {
        let mut reader = consumer(rate).await?;
        expect_phase(&mut mic, &radio, Phase::Starting).await?;
        if call > 0 {
            // Until the link drains, a packet can predate the second reader.
            assert!(mute::silences(mic.mute.changes(), mic.mute.arriving()));
            mic.mute.caught_up();
            assert!(!mute::silences(mic.mute.changes(), mic.mute.arriving()));
        }
        let (recording, mut drain) = recording::record(&mut reader);
        let input = mic.worker.as_ref().unwrap().input.clone();
        if rate == 16000 {
            // Reopen just after a packet, with almost a whole period to wait.
            sleep(Duration::from_millis(27)).await;
        }
        send_tone(&input, 42, mic.mute.arriving()).await?;
        expect_phase(&mut mic, &radio, Phase::Active).await?;
        // Drain the tone so no previous audio can satisfy the onset check.
        sleep(Duration::from_millis(300)).await;
        reader.kill().await?;
        recording.await?;
        let pcm = drain();
        check_tone(&pcm, rate)?;
        if rate == 16000 {
            let first = pcm
                .chunks_exact(2)
                .position(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300)
                .context("missing new tone")?;
            eprintln!("standby tone at {} ms", first as f64 / 16.0);
            assert!(first < rate / 10, "new tone at sample {first}");
        }
        let idle = timeout(Duration::from_secs(2), mic.changed()).await?;
        mic.advance(idle, &radio).await;
        assert_eq!(*radio.sent.borrow(), [START]);
        let state = serde_json::to_value(&mic)?;
        assert_eq!(state["hdMic"], "active");
        assert_eq!(state["hdMicStandby"], true);
        assert!(
            state["hdMicStats"]["firstPcmMs"]
                .as_u64()
                .is_some_and(|ms| ms > 0)
        );
        assert!(state.get("hdMicMuted").is_none());
        assert!(!mic.requested() && mic.input().sender.is_none() && !mic.input().recover);
    }
    mic.keep_on(false);
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    assert_eq!(*radio.sent.borrow(), [START, STOP]);
    successful_call(&mut mic, &radio).await
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn reusable_input_survives_a_silent_start() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = after_call(&radio).await?;
    let mut reader = consumer(48000).await?;
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    let mut pcm = reader.stdout.take().unwrap();
    let drain =
        tokio::spawn(async move { tokio::io::copy(&mut pcm, &mut tokio::io::sink()).await });
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    let stats = &serde_json::to_value(&mic)?["hdMicStats"];
    assert_eq!(stats["startupTimeouts"], 1);
    assert_eq!(stats["stalls"], 0);
    reader.kill().await?;
    drain.await??;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    assert_eq!(*radio.sent.borrow(), [START, STOP, START, STOP]);
    assert_eq!(mic.session_mode(), Some(Mode::Plain));
    // The previous reader left without receiving audio. The new reader
    // still gets both retries, even before a single packet arrives.
    let mut next = consumer(48000).await?;
    let mut pcm = next.stdout.take().unwrap();
    let drain =
        tokio::spawn(async move { tokio::io::copy(&mut pcm, &mut tokio::io::sink()).await });
    for _ in 0..2 {
        expect_phase(&mut mic, &radio, Phase::Starting).await?;
        expect_phase(&mut mic, &radio, Phase::Ready).await?;
    }
    next.kill().await?;
    drain.await??;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    successful_call(&mut mic, &radio).await
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn the_third_start_can_recover_on_the_same_input() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = armed(&radio).await?;
    mic.offer_trial();
    for recover in [true, false] {
        let mut reader = consumer(48000).await?;
        let mut out = reader.stdout.take().unwrap();
        let recording = tokio::spawn(async move {
            let mut pcm = Vec::new();
            out.read_to_end(&mut pcm).await.map(|_| pcm)
        });
        for attempt in 1..=3 {
            assert_eq!(mic.changed().await, Phase::Starting);
            if recover && attempt != 2 {
                // Both playback commands can take up to two seconds each.
                sleep(Duration::from_millis(3200)).await;
            }
            mic.advance(Phase::Starting, &radio).await;
            assert!(
                mic.requested(),
                "timed out before START (attempt={attempt})"
            );
            if attempt < 3 {
                expect_phase(&mut mic, &radio, Phase::Ready).await?;
                assert_eq!(serde_json::to_value(&mic)?["hdMicTrial"]["aac"], !recover);
            }
        }
        if recover {
            let input = mic.worker.as_ref().unwrap().input.clone();
            send_tone(&input, 0, 0).await?;
            expect_phase(&mut mic, &radio, Phase::Active).await?;
            let state = serde_json::to_value(&mic)?;
            assert_eq!(state["hdMicTrial"]["aac"], true);
            assert_eq!(state["hdMicTrial"]["opus"], false);
            // After a third-try success this same reader can recover again.
            expect_phase(&mut mic, &radio, Phase::Ready).await?;
            expect_phase(&mut mic, &radio, Phase::Starting).await?;
            reader.kill().await?;
            expect_phase(&mut mic, &radio, Phase::Ready).await?;
            // Neither previous attempt supplied any voice.
            let pcm = recording.await??;
            let voiced = pcm
                .chunks_exact(2)
                .filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300)
                .count();
            assert!(voiced > 48000, "less than a second of voice after retry");
        } else {
            expect_phase(&mut mic, &radio, Phase::NoAudio).await?;
            reader.kill().await?;
            recording.await??;
            assert!(mic.worker.is_none());
            assert_eq!(serde_json::to_value(&mic)?["hdMicError"], "noAudio");
        }
    }
    assert_eq!(*radio.sent.borrow(), [START, STOP].repeat(7));
    Ok(())
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn no_audio_at_startup() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let protect = if let Ok(path) = std::env::var("PLASMAPODS_POLICY_LAB") {
        assert_eq!(path, std::env::var("PIPEWIRE_RUNTIME_DIR")?);
        Some("AA:11:22:33:44:55".parse()?)
    } else {
        None
    };
    let mut mic = Microphone {
        phase: Some(Phase::Opening),
        worker: Some(Worker::new(
            "AirPods".into(),
            protect,
            true,
            &Microphone::default(),
        )),
        ..Default::default()
    };
    let ready = mic.changed().await;
    assert_eq!(ready, Phase::Ready);
    mic.advance(ready, &radio).await;
    let mut reader = consumer(48000).await?;
    let start = timeout(Duration::from_secs(3), mic.changed()).await?;
    assert_eq!(start, Phase::Starting);
    mic.advance(start, &radio).await;
    let mut pcm = reader.stdout.take().unwrap();
    let drain =
        tokio::spawn(async move { tokio::io::copy(&mut pcm, &mut tokio::io::sink()).await });
    for _ in 0..2 {
        expect_phase(&mut mic, &radio, Phase::Ready).await?;
        expect_phase(&mut mic, &radio, Phase::Starting).await?;
    }
    expect_phase(&mut mic, &radio, Phase::NoAudio).await?;
    reader.kill().await?;
    drain.await??;
    assert_eq!(*radio.sent.borrow(), [START, STOP].repeat(3));
    assert!(mic.worker.is_none() && mic.can_enable());
    let state = serde_json::to_value(&mic)?;
    assert_eq!(state["hdMic"], "failed");
    assert_eq!(state["hdMicError"], "noAudio");
    mic.available(&radio, false).await?;
    assert!(serde_json::to_value(&mic)?.get("hdMicError").is_none());
    Ok(())
}

#[tokio::test]
async fn time_unworn_preserves_both_retries() -> Result<()> {
    let (demand, _) = watch::channel(Some(Arc::default()));
    let mic = Microphone::default();
    let mut capture = Capture::new("AirPods".into(), Some(demand), &mic);
    // The second time, one is back in before the request times out.
    for reports in [&[Some(0)][..], &[Some(0), Some(1)]] {
        capture.unworn.wait_for(|unworn| !unworn).await?;
        for &worn in reports {
            mic.report_worn(worn);
        }
        assert!(
            capture.take_retry(),
            "silence is expected after {reports:?}"
        );
        mic.report_worn(Some(1));
    }
    assert!(capture.take_retry());
    capture.unworn.wait_for(|unworn| !unworn).await?;
    // The other AirPod changes nothing.
    mic.report_worn(Some(2));
    assert!(capture.take_retry());
    assert!(capture.take_retry());
    assert!(!capture.take_retry());
    // A removal still lets us wait for an AirPod after both retries.
    mic.report_worn(Some(0));
    assert!(capture.take_retry());
    // An older widget asked for one call only.
    capture.demand = None;
    assert!(!capture.take_retry());
    Ok(())
}

#[tokio::test]
async fn a_request_queued_before_a_removal_is_dropped() -> Result<()> {
    let radio = Radio::default();
    let (mut mic, _packets) = crate::microphone::tests::armed();
    let (demand, requested) = watch::channel(Some(Arc::default()));
    mic.worker.as_mut().unwrap().demand = Some(requested);
    let capture = Capture::new("AirPods".into(), Some(demand), &mic);
    mic.report_worn(Some(0));
    mic.advance(Phase::Starting, &radio).await;
    assert!(radio.sent.borrow().is_empty() && !mic.requested());
    // The worker returns to its silence at once, not after waiting for START.
    let (_input, mut packets) = mpsc::channel(1);
    let (events, _rx) = mpsc::channel(1);
    let read = next_packet(&mut packets, &events, &capture, true);
    assert!(timeout(Duration::from_secs(1), read).await??.is_none());
    mic.report_worn(Some(1));
    // A stale event cannot start capture. Only a fresh request may do so.
    mic.advance(Phase::Starting, &radio).await;
    assert!(radio.sent.borrow().is_empty());
    capture
        .demand
        .as_ref()
        .unwrap()
        .send_replace(Some(Arc::default()));
    mic.advance(Phase::Starting, &radio).await;
    assert_eq!(*radio.sent.borrow(), [START]);
    Ok(())
}

// The AirPods send microphone audio only while at least one is worn.
#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn the_same_reader_waits_for_an_airpod_to_be_worn() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = armed(&radio).await?;
    let mut requested = mic.worker.as_ref().unwrap().demand.clone().unwrap();
    let mut reader = consumer(48000).await?;
    let mut pcm = reader.stdout.take().unwrap();
    let (heard, heard_so_far) = watch::channel(0);
    let drain = tokio::spawn(async move {
        let mut block = [0; 4096];
        while let n @ 1.. = pcm.read(&mut block).await? {
            heard.send_modify(|total| *total += n);
        }
        std::io::Result::Ok(())
    });
    // One is back in before the first request times out. Its silence is explained.
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    mic.report_worn(Some(0));
    mic.report_worn(Some(1));
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    // Both come out while a busy session leaves the next request queued. The app
    // keeps getting silence, and the request is never sent.
    drop(requested.wait_for(Option::is_some).await?);
    mic.report_worn(Some(0));
    let before = *heard_so_far.borrow();
    sleep(Duration::from_millis(1500)).await;
    let silence = *heard_so_far.borrow() - before;
    assert!(silence > 96_000, "only {silence} bytes in 1.5 seconds");
    assert_eq!(mic.changed().await, Phase::Starting);
    mic.advance(Phase::Starting, &radio).await;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    mic.report_worn(Some(1));
    // Both AirPods come out before the first audio, then during the call.
    for (voice, sent) in [(false, 3), (true, 5), (true, 7)] {
        expect_phase(&mut mic, &radio, Phase::Starting).await?;
        assert_eq!(radio.sent.borrow().len(), sent);
        if voice {
            let input = mic.worker.as_ref().unwrap().input.clone();
            stream(input, 40).await?;
            expect_phase(&mut mic, &radio, Phase::Active).await?;
        }
        if sent == 7 {
            break;
        }
        mic.report_worn(Some(0));
        expect_phase(&mut mic, &radio, Phase::Ready).await?;
        // Past the settling time that would otherwise bring another request.
        let early = timeout(Duration::from_millis(1500), mic.changed()).await;
        assert!(early.is_err(), "{early:?} while neither AirPod is worn");
        mic.report_worn(Some(1));
    }
    reader.kill().await?;
    drain.await??;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    assert_eq!(*radio.sent.borrow(), [START, STOP].repeat(4));
    // An app that opens the input before an AirPod is worn waits as well.
    mic.report_worn(Some(0));
    let mut reader = consumer(48000).await?;
    let early = timeout(Duration::from_millis(500), mic.changed()).await;
    assert!(early.is_err(), "{early:?} while neither AirPod is worn");
    reader.kill().await?;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    assert_eq!(radio.sent.borrow().len(), 8);
    Ok(())
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn a_busy_session_still_lets_the_stop_settle() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = after_call(&radio).await?;
    let mut reader = consumer(48000).await?;
    let mut pcm = reader.stdout.take().unwrap();
    let drain =
        tokio::spawn(async move { tokio::io::copy(&mut pcm, &mut tokio::io::sink()).await });
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    // The request times out while the session is busy.
    sleep(Duration::from_secs(5)).await;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    let stopped = Instant::now();
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    let settled = stopped.elapsed();
    assert!(settled >= Duration::from_millis(900), "only {settled:?}");
    reader.kill().await?;
    drain.await??;
    Ok(())
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn next_reader_does_not_get_the_previous_call() -> Result<()> {
    let _bus = lab().await?;
    for rate in [64000, 16000] {
        check_reader_isolation(rate).await?;
    }
    Ok(())
}

async fn check_reader_isolation(rate: usize) -> Result<()> {
    let (input, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(1);
    let (demand, mut requested) = watch::channel(None);
    let worker = tokio::spawn(run(packets, events, None, worn(Some(demand))));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    let mut reader = consumer(rate).await?;
    assert_eq!(phases.recv().await, Some(Phase::Starting));
    requested.borrow().as_ref().unwrap().notify_one();
    // Keep the original sender, or the worker stops when the call ends.
    let call = input.clone();
    let voice = tokio::spawn(async move { send_tone(&call, 0, 0).await });
    // A busy session leaves Active unread, so the worker cannot report Ready.
    sleep(Duration::from_millis(900)).await;
    reader.kill().await?;
    timeout(Duration::from_secs(1), requested.wait_for(Option::is_none)).await??;
    voice.abort();

    let mut reader = consumer(rate).await?;
    sleep(Duration::from_millis(300)).await;
    for phase in [Phase::Active, Phase::Ready, Phase::Starting] {
        assert_eq!(phases.recv().await, Some(phase));
    }
    let mut pcm = vec![0; rate / 2];
    let out = reader.stdout.as_mut().context("No samples")?;
    timeout(Duration::from_secs(2), out.read_exact(&mut pcm)).await??;
    let voiced = pcm
        .chunks_exact(2)
        .filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300);
    let voiced = voiced.count();
    eprintln!("{voiced} samples from the previous call");
    assert_eq!(voiced, 0, "previous call audible at {rate} Hz");
    assert!(!worker.is_finished());
    reader.kill().await?;
    worker.abort();
    Ok(())
}
