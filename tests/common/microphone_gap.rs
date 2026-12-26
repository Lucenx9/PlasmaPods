use super::*;
use crate::microphone::{Microphone, Mode, START, STOP, Worker, tests::Radio};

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
    expect_phase(mic, radio, Phase::Ready).await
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
    reader.kill().await?;
    drain.await??;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    assert_eq!(*radio.sent.borrow(), [START, STOP, START, STOP]);
    assert_eq!(mic.session_mode(), Some(Mode::Plain));
    successful_call(&mut mic, &radio).await
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn reusable_input_retries_once_while_the_reader_stays() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = after_call(&radio).await?;
    for recover in [true, false] {
        let mut reader = consumer(48000).await?;
        let mut out = reader.stdout.take().unwrap();
        let recording = tokio::spawn(async move {
            let mut pcm = Vec::new();
            out.read_to_end(&mut pcm).await.map(|_| pcm)
        });
        for retry in [false, true] {
            assert_eq!(mic.changed().await, Phase::Starting);
            if recover {
                // Both playback commands can take up to two seconds each.
                sleep(Duration::from_millis(3200)).await;
            }
            mic.advance(Phase::Starting, &radio).await;
            assert!(mic.requested(), "timed out before START (retry={retry})");
            if !retry {
                expect_phase(&mut mic, &radio, Phase::Ready).await?;
            }
        }
        if recover {
            let input = mic.worker.as_ref().unwrap().input.clone();
            send_tone(&input, 0, 0).await?;
            expect_phase(&mut mic, &radio, Phase::Active).await?;
            reader.kill().await?;
            expect_phase(&mut mic, &radio, Phase::Ready).await?;
            // The first call used silence. Only the retry can supply this tone.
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
    assert_eq!(*radio.sent.borrow(), [START, STOP].repeat(5));
    Ok(())
}

#[tokio::test]
async fn count_only_complete_writes_to_the_decoder() -> Result<()> {
    let (input, mut packets) = mpsc::channel(2);
    let mut packet = framing::AUDIO.to_vec();
    packet.resize(22, 0);
    for _ in 0..2 {
        packet.extend([0, 0, 0, 0, 1, 0]);
    }
    input.send(Packet::new(packet.clone(), 0)).await?;
    packet.pop();
    input.send(Packet::new(packet, 0)).await?;
    drop(input);
    let (repeated, _repeats) = mpsc::unbounded_channel();
    let mut units_sent = 0;
    let error = send_frames(tokio::io::sink(), &mut packets, &repeated, &mut units_sent)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Malformed audio");
    assert_eq!(units_sent, 2);

    let (input, mut packets) = mpsc::channel(1);
    stream(input, 1).await?;
    let (writer, reader) = tokio::io::duplex(1);
    drop(reader);
    let mut units_sent = 0;
    let error = send_frames(writer, &mut packets, &repeated, &mut units_sent)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Decoder input closed");
    assert_eq!(units_sent, 0);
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
    let phase = timeout(Duration::from_secs(4), mic.changed()).await?;
    mic.advance(phase, &radio).await;
    reader.kill().await?;
    drain.await??;
    assert_eq!(*radio.sent.borrow(), [START, STOP]);
    assert!(mic.worker.is_none() && mic.can_enable());
    let state = serde_json::to_value(&mic)?;
    assert_eq!(state["hdMic"], "failed");
    assert_eq!(state["hdMicError"], "noAudio");
    mic.available(&radio, false).await?;
    assert!(serde_json::to_value(&mic)?.get("hdMicError").is_none());
    Ok(())
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn same_reader_gets_voice_after_a_radio_gap() -> Result<()> {
    let _bus = lab().await?;
    let (input, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(1);
    let (demand, requested) = watch::channel(None);
    let worker = tokio::spawn(run(packets, events, None, worn(Some(demand))));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    let mut reader = consumer(48000).await?;
    assert_eq!(phases.recv().await, Some(Phase::Starting));
    requested.borrow().as_ref().unwrap().notify_one();
    let mut out = reader.stdout.take().unwrap();
    let recording = tokio::spawn(async move {
        let mut pcm = Vec::new();
        out.read_to_end(&mut pcm).await.map(|_| pcm)
    });

    // Prime the decoder with silence so only the resumed stream can supply the tone.
    stream(input.clone(), 40).await?;
    assert_eq!(phases.recv().await, Some(Phase::Active));
    sleep(Duration::from_millis(1200)).await;
    if worker.is_finished() {
        worker.await??;
        anyhow::bail!("Source closed during the gap");
    }
    // The continuous audio tests exercise packet jitter separately.
    send_tone(&input, 0, 0).await?;
    assert!(requested.borrow().is_some());
    assert_eq!(phases.try_recv(), Err(mpsc::error::TryRecvError::Empty));

    // A longer loss requests audio once more. A permanent one must still
    // close the source while the app is listening.
    for phase in [Phase::Ready, Phase::Starting] {
        let next = timeout(Duration::from_secs(4), phases.recv()).await?;
        assert_eq!(next, Some(phase));
    }
    requested.borrow().as_ref().unwrap().notify_one();
    let end = timeout(Duration::from_secs(4), worker).await???;
    assert_eq!(end, Phase::NoAudio);
    reader.kill().await?;
    check_tone(&recording.await??, 48000)
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn a_mute_sends_silence_until_it_ends() -> Result<()> {
    let _bus = lab().await?;
    let (input, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(1);
    let (demand, requested) = watch::channel(None);
    let mute = Mute::default();
    let capture = Capture::new(
        "AirPods".into(),
        Some(demand),
        watch::channel(false).1,
        mute.clone(),
    );
    let worker = tokio::spawn(run(packets, events, None, capture));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    let mut reader = consumer(48000).await?;
    assert_eq!(phases.recv().await, Some(Phase::Starting));
    requested.borrow().as_ref().unwrap().notify_one();
    let mut out = reader.stdout.take().unwrap();
    let (heard, mut peaks) = mpsc::unbounded_channel();
    let recording = tokio::spawn(async move {
        let mut pcm = [0; 1024];
        while out.read_exact(&mut pcm).await.is_ok() {
            let samples = pcm
                .chunks_exact(2)
                .map(|s| i16::from_le_bytes([s[0], s[1]]));
            let _ = heard.send(samples.map(i16::unsigned_abs).max().unwrap());
        }
    });
    for muted in [true, false, true] {
        mute.set(muted);
        send_tone(&input, 0, mute.changes()).await?;
        // Let the buffer drain before judging this part of the recording.
        sleep(Duration::from_millis(400)).await;
        let heard: Vec<_> = std::iter::from_fn(|| peaks.try_recv().ok()).collect();
        let loudest = *heard.iter().max().expect("the app got no samples");
        assert_eq!(loudest < 100, muted, "peak {loudest}");
    }
    worker.abort();
    reader.kill().await?;
    recording.await?;
    Ok(())
}

#[tokio::test]
async fn time_unworn_keeps_the_only_retry() -> Result<()> {
    let (demand, _) = watch::channel(Some(Arc::default()));
    let mic = Microphone::default();
    let mut capture = Capture::new(
        "AirPods".into(),
        Some(demand),
        mic.unworn.subscribe(),
        mic.mute.clone(),
    );
    assert!(!capture.take_retry(), "nothing explains the silence");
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
    capture.can_retry = true;
    assert!(capture.take_retry() && capture.can_retry);
    capture.unworn.wait_for(|unworn| !unworn).await?;
    // The other AirPod changes nothing.
    mic.report_worn(Some(2));
    assert!(capture.take_retry());
    assert!(!capture.take_retry());
    // The decoder never got as far as a request. Only a removal explains that.
    capture.can_retry = true;
    capture.demand.as_ref().unwrap().send_replace(None);
    assert!(!capture.take_retry());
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
    let (_demand, requested) = watch::channel(Some(Arc::<Notify>::default()));
    mic.worker.as_mut().unwrap().demand = Some(requested);
    let unworn = mic.unworn.subscribe();
    mic.report_worn(Some(0));
    mic.advance(Phase::Starting, &radio).await;
    assert!(radio.sent.borrow().is_empty() && !mic.requested());
    // The worker returns to its silence at once, not after waiting for START.
    let (_decoder, mut pcm) = tokio::io::duplex(1);
    let mut block = [0; 2];
    let start = Some(Arc::default());
    let read = read_block(&mut pcm, &mut block, start, &unworn);
    assert!(timeout(Duration::from_secs(1), read).await?.is_none());
    mic.report_worn(Some(1));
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
    // The request times out after three seconds, but the session is busy for two more.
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
    let (input, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(1);
    let (demand, mut requested) = watch::channel(None);
    let worker = tokio::spawn(run(packets, events, None, worn(Some(demand))));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    let mut reader = consumer(64000).await?;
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

    let mut reader = consumer(64000).await?;
    sleep(Duration::from_millis(300)).await;
    for phase in [Phase::Active, Phase::Ready, Phase::Starting] {
        assert_eq!(phases.recv().await, Some(phase));
    }
    let mut pcm = vec![0; 32000];
    let out = reader.stdout.as_mut().context("No samples")?;
    timeout(Duration::from_secs(2), out.read_exact(&mut pcm)).await??;
    let voiced = pcm
        .chunks_exact(2)
        .filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300);
    let voiced = voiced.count();
    eprintln!("{voiced} samples from the previous call");
    // PipeWire itself can keep under 1 ms while its source is paused.
    assert!(voiced < 64, "heard {voiced} samples from the previous call");
    assert!(!worker.is_finished());
    reader.kill().await?;
    worker.abort();
    Ok(())
}

fn numbered(start: u8, mute: u64) -> Packet {
    let mut packet = framing::AUDIO.to_vec();
    packet.resize(22, 0);
    for unit in start..start + 4 {
        packet.extend((u32::from(unit) * 180).to_le_bytes());
        packet.extend([1, unit]);
    }
    Packet::new(packet, mute)
}

// A lost packet must not shorten the voice around it.
#[tokio::test]
async fn a_lost_packet_is_filled_with_the_last_unit() -> Result<()> {
    let (input, mut packets) = mpsc::channel(3);
    for start in [0, 4, 12] {
        input.send(numbered(start, 0)).await?;
    }
    drop(input);
    let (mut sent, mut frames, mut expected) = (0, Vec::new(), Vec::new());
    let (repeated, mut repeats) = mpsc::unbounded_channel();
    send_frames(&mut frames, &mut packets, &repeated, &mut sent).await?;
    for (index, unit) in (0..8).chain([7; 4]).chain(12..16).enumerate() {
        framing::frame(&mut expected, index as u64, &[unit])?;
    }
    assert_eq!(frames, expected);
    assert_eq!(sent, 16);
    // The playout buffer learns which of the decoded blocks are repeats.
    for unit in 0..16 {
        let repeat = repeats.recv().await.map(|tag| tag.repeat);
        assert_eq!(repeat, Some((8..12).contains(&unit)), "{unit}");
    }
    Ok(())
}

// The packet before the last is lost, and the mute changes before the last.
async fn check_change(before: u64, after: u64) -> Result<()> {
    let (input, mut packets) = mpsc::channel(3);
    for (start, mute) in [(0, before), (4, before), (12, after)] {
        input.send(numbered(start, mute)).await?;
    }
    drop(input);
    let (mut frames, mut expected) = (Vec::new(), Vec::new());
    let (tagged, mut tags) = mpsc::unbounded_channel();
    send_frames(&mut frames, &mut packets, &tagged, &mut 0).await?;
    for (index, unit) in (0..8).chain(12..16).enumerate() {
        framing::frame(&mut expected, index as u64, &[unit])?;
        let tag = tags.recv().await.context("missing tag")?;
        let mute = if unit < 8 { before } else { after };
        assert_eq!((tag.repeat, tag.mute), (false, mute));
    }
    assert_eq!(frames, expected, "{before} {after}");
    Ok(())
}

// The unit before a gap can hold words from before or during a mute.
#[tokio::test]
async fn a_repeat_never_crosses_a_mute() -> Result<()> {
    check_change(0, 1).await?;
    check_change(1, 2).await?;
    // The mute can also come and go within the gap.
    check_change(0, 2).await
}
