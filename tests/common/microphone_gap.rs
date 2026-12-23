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
    let mut mic = Microphone {
        phase: Some(Phase::Opening),
        session_mode: Some(Mode::Plain),
        worker: Some(Worker::new(None, true)),
        ..Default::default()
    };
    expect_phase(&mut mic, radio, Phase::Ready).await?;
    successful_call(&mut mic, radio).await?;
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
            send_tone(&input, 0).await?;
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
    input.send(Zeroizing::new(packet.clone())).await?;
    packet.pop();
    input.send(Zeroizing::new(packet)).await?;
    drop(input);
    let mut units_sent = 0;
    let error = send_frames(tokio::io::sink(), &mut packets, &mut units_sent)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Malformed audio");
    assert_eq!(units_sent, 2);

    let (input, mut packets) = mpsc::channel(1);
    stream(input, 1).await?;
    let (writer, reader) = tokio::io::duplex(1);
    drop(reader);
    let mut units_sent = 0;
    let error = send_frames(writer, &mut packets, &mut units_sent)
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
        worker: Some(Worker::new(protect, true)),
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
    let worker = tokio::spawn(run(packets, events, None, Some(demand)));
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
    send_tone(&input, 0).await?;
    assert!(requested.borrow().is_some());
    assert_eq!(phases.try_recv(), Err(mpsc::error::TryRecvError::Empty));

    // A permanent loss must still close the source while the app is listening.
    let error = timeout(Duration::from_secs(4), worker).await??.unwrap_err();
    assert_eq!(error.to_string(), "PCM timeout");
    reader.kill().await?;
    check_tone(&recording.await??, 48000)
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn next_reader_does_not_get_the_previous_call() -> Result<()> {
    let _bus = lab().await?;
    let (input, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(1);
    let (demand, mut requested) = watch::channel(None);
    let worker = tokio::spawn(run(packets, events, None, Some(demand)));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    let mut reader = consumer(64000).await?;
    assert_eq!(phases.recv().await, Some(Phase::Starting));
    requested.borrow().as_ref().unwrap().notify_one();
    // Keep the original sender, or the worker stops when the call ends.
    let call = input.clone();
    let voice = tokio::spawn(async move { send_tone(&call, 0).await });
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
