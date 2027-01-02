use super::*;
use tokio::process::ChildStdin;

const FRAME: usize = 1280; // 20 ms at 64 kHz

// 20 ms of synthetic 600 Hz at 16 kHz, encoded with libopus 1.5.2 (24 kbit/s).
const TONE: &[u8] = &[
    0xb8, 0xb5, 0x37, 0xd3, 0xd2, 0x5e, 0x66, 0xf0, 0xc0, 0xaf, 0x17, 0xd9, 0xf9, 0x5d, 0x19, 0x73,
    0xec, 0x38, 0xad, 0x62, 0x72, 0xc4, 0xc8, 0xab, 0x4a, 0x3b, 0x75, 0xd4, 0x73, 0xbd, 0xaa, 0xf6,
    0xde, 0x25, 0x13, 0x69, 0x22, 0xf1, 0x20, 0xc9, 0x41, 0x13, 0x3c, 0xf9, 0x8f, 0x9c, 0x77, 0x1d,
    0x40, 0x19, 0x66, 0x40, 0x02, 0xc6, 0xc9, 0x41, 0x92, 0x69, 0xc1, 0x95,
];

fn audio(first: u16, count: u16, data: &[u8]) -> Vec<u8> {
    let mut packet = vec![1, 0, 9];
    packet.extend((count * (5 + data.len() as u16)).to_le_bytes());
    for i in 0..count {
        packet.extend([128, 0]);
        packet.extend(first.wrapping_add(i).to_le_bytes());
        packet.push(data.len() as u8);
        packet.extend(data);
    }
    packet
}

#[test]
fn dictation_conceals_one_damaged_frame_and_resumes() -> Result<()> {
    let mut voice = Voice::default();
    let mut blocks = 0;
    for (seq, data) in [(0, TONE), (1, &[0xff][..]), (2, TONE)] {
        voice.accept(&audio(seq, 1, data), 0, |_| blocks += 1)?;
    }
    assert_eq!(blocks, 8);
    voice.accept(&audio(3, 1, &[0xff]), 0, |_| {})?;
    assert!(voice.accept(&audio(4, 1, &[0xff]), 0, |_| {}).is_err());
    Ok(())
}

#[test]
fn dictation_fades_into_and_out_of_concealed_frames() -> Result<()> {
    const RAMP: usize = 128; // 2 ms at 64 kHz
    // Four good frames, then these. Returns the sound from the fifth on.
    let record = |frames: &[(u16, &[u8])]| {
        let mut voice = Voice::default();
        let mut pcm = Vec::new();
        for (seq, data) in [0, 1, 2, 3].map(|seq| (seq, TONE)).iter().chain(frames) {
            voice.accept(&audio(*seq, 1, data), 0, |block| {
                let samples = block.as_chunks::<2>().0.iter();
                pcm.extend(samples.map(|bytes| i16::from_le_bytes(*bytes)));
            })?;
        }
        Ok::<_, anyhow::Error>(pcm.split_off(4 * FRAME))
    };
    let steady = record(&[(4, TONE), (5, TONE), (6, TONE)])?;
    let energy = |pcm: &[i16]| {
        pcm[FRAME + RAMP..2 * FRAME]
            .iter()
            .map(|&sample| i64::from(sample).pow(2))
            .sum::<i64>()
    };
    for (name, frames) in [
        ("damaged", [(4, &[0xff][..]), (5, TONE), (6, TONE)]),
        ("missing", [(5, TONE), (6, TONE), (7, TONE)]),
    ] {
        let pcm = record(&frames)?;
        assert_ne!(pcm[64], 0, "{name}: cut off within a millisecond");
        assert!(pcm[RAMP..FRAME].iter().all(|&s| s == 0), "{name}: too long");
        // The tone is at its loudest about 0.4 ms into a frame.
        let (back, full) = (pcm[FRAME + 24], steady[FRAME + 24]);
        assert!(
            back.unsigned_abs() < full.unsigned_abs() / 3,
            "{name}: {back} of {full}"
        );
        assert!(
            energy(&pcm) > energy(&steady) / 4,
            "{name}: tone did not recover"
        );
    }
    Ok(())
}

#[tokio::test]
async fn dictation_fades_a_word_only_once_after_an_underrun() -> Result<()> {
    let damaged = [vec![0x1b, 33, 1], audio(6, 1, &[0xff])].concat();
    for (name, late) in [("damaged", damaged), ("missing", packet(7, 1))] {
        // Six frames fill 16 blocks exactly, so nothing is left to interpolate.
        let (mut speech, service) = dictated(6)?;
        let now = Instant::now();
        while speech.playout.pending() {
            speech.playout.next(0, now).context("Missing voice")?;
        }
        let faded = speech.playout.next(0, now + CADENCE * 5);
        assert!(faded.context("Missing silence")?.iter().any(|&b| b != 0));
        speech.push(&late, &service, 0)?;
        for _ in 0..2 {
            let block = speech.playout.next(0, now).context("Missing block")?;
            assert!(block.iter().all(|&b| b == 0), "{name}: faded twice");
        }
    }
    Ok(())
}

// The largest change between two samples. Steady speech from TONE stays below 750.
fn largest_step(pcm: &[u8]) -> i32 {
    let samples = pcm.as_chunks::<2>().0.iter();
    let samples: Vec<_> = samples.map(|b| i32::from(i16::from_le_bytes(*b))).collect();
    let steps = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.max().unwrap_or(0)
}

fn dictated(frames: u16) -> Result<(Speech, Arc<Service>)> {
    let (mic, _packets) = armed();
    let (service, _peer) = Service::simulated()?;
    let mut capture = Capture::new("Test".into(), None, &mic);
    capture.reader.0 -= Duration::from_secs(1);
    let mut speech = Speech::new(&capture);
    for seq in 0..frames {
        speech.push(&packet(seq, 1), &service, 0)?;
    }
    Ok((speech, service))
}

#[tokio::test]
async fn dictation_fades_across_a_long_gap_while_voice_is_queued() -> Result<()> {
    // Six frames fill whole blocks. Five leave part of a block.
    for frames in [6, 5] {
        let (mut speech, service) = dictated(frames)?;
        speech.push(&packet(frames + 5, 1), &service, 0)?;
        let mut heard = Vec::new();
        while speech.playout.pending() {
            let pcm = speech
                .playout
                .next(0, Instant::now() + Duration::from_millis(100));
            heard.extend_from_slice(&pcm.context("Missing voice")?);
        }
        // Voice before the gap and after it.
        let voiced = |pcm: &[u8]| pcm.iter().any(|&b| b != 0);
        assert!(voiced(&heard[..heard.len() / 2]) && voiced(&heard[heard.len() - BLOCK..]));
        let step = largest_step(&heard);
        assert!(step < 750, "{frames} frames: jumped by {step}");
    }
    Ok(())
}

// The app has heard silence, and part of a block of voice is left.
fn underrun() -> Result<(Speech, Arc<Service>, Instant)> {
    let (mut speech, service) = dictated(5)?;
    let now = Instant::now() + Duration::from_millis(100);
    while speech.playout.pending() {
        speech.playout.next(0, now).context("Missing voice")?;
    }
    speech.playout.next(0, now).context("Missing silence")?;
    assert!(!speech.voice.partial.is_empty());
    Ok((speech, service, now))
}

#[tokio::test]
async fn dictation_drops_old_voice_when_a_gap_follows_an_underrun() -> Result<()> {
    // Later frames in the same packet follow voice, not silence.
    assert!(!dictated(1)?.0.voice.faded);
    // Five frames were heard. The next one is missing, or the next five are.
    for (seq, silent) in [(6, 2), (10, 0)] {
        let (mut speech, service, now) = underrun()?;
        speech.push(&packet(seq, 1), &service, 0)?;
        let mut blocks = Vec::new();
        while speech.playout.pending() {
            let block = speech.playout.next(0, now + Duration::from_millis(100));
            blocks.push(block.context("Missing block")?.iter().any(|&b| b != 0));
        }
        let voice = blocks.iter().position(|&voiced| voiced);
        assert_eq!(voice, Some(silent), "{seq}: {blocks:?}");
        // Two frames fill five blocks. One fills two.
        assert_eq!(blocks.len(), if silent == 0 { 2 } else { 5 });
    }
    Ok(())
}

#[tokio::test]
async fn dictation_ends_silently_after_an_underrun() -> Result<()> {
    let (mut speech, _service, _) = underrun()?;
    let (mut output, _input) = tokio::net::unix::pipe::pipe()?;
    speech.finish(&mut output, &mut Instant::now()).await?;
    assert_eq!(queued(&output)?, 0);
    Ok(())
}

#[tokio::test]
async fn dictation_fades_out_when_the_stream_ends() -> Result<()> {
    for frames in [6, 5] {
        let (mut speech, _service) = dictated(frames)?;
        let (mut output, mut input) = tokio::net::unix::pipe::pipe()?;
        let mut heard = Vec::new();
        let stream = async {
            speech.finish(&mut output, &mut Instant::now()).await?;
            drop(output);
            Ok::<_, anyhow::Error>(())
        };
        let (ended, read) = tokio::join!(stream, input.read_to_end(&mut heard));
        ended?;
        read?;
        // A late tick can pad the pipe with silence after the fade. Check
        // that the tone reaches its last 15 ms, measured from the start.
        let tail = usize::from(frames) * FRAME * 2 - 2 * BLOCK;
        assert!(heard.iter().skip(tail).any(|&b| b != 0));
        // The switch to regular HD continues with silence.
        heard.extend([0; 2]);
        // This is after the gain, which is at most 5.02.
        let step = largest_step(&heard);
        assert!(step < 3750, "{frames} frames: jumped by {step}");
    }
    Ok(())
}

#[test]
fn hd_trial_only_confirms_decoded_opus() -> Result<()> {
    let mut voice = Voice::default();
    assert!(voice.accept(&audio(0, 1, &[0xff]), 0, |_| {}).is_err());
    voice.accept(&audio(0, 1, &[0xb8]), 0, |_| {})?;
    assert!(
        !voice.stats.opus_decoded.load(Relaxed),
        "header without audio"
    );
    voice.accept(&audio(1, 1, TONE), 1, |_| {})?;
    assert!(!voice.stats.opus_decoded.load(Relaxed));
    voice.accept(&audio(2, 1, TONE), 2, |_| {})?;
    assert!(voice.stats.opus_decoded.load(Relaxed));
    Ok(())
}

#[test]
fn hd_diagnostics_keep_opus_errors_across_mute_and_ignore_duplicates() -> Result<()> {
    let mut voice = Voice::default();
    let stats = voice.stats.clone();
    for (seq, data, mute) in [
        (0, TONE, 0),
        (1, &[0xff][..], 0),
        (1, TONE, 0),
        (3, TONE, 1),
        (4, TONE, 2),
    ] {
        voice.accept(&audio(seq, 1, data), mute, |_| {})?;
    }
    assert_eq!(stats.opus_frames.load(Relaxed), 4);
    assert_eq!(stats.opus_missing.load(Relaxed), 1);
    assert_eq!(stats.opus_errors.load(Relaxed), 1);
    Ok(())
}

#[test]
fn dictation_decodes_three_frames_at_the_source_rate_and_ignores_repeats() -> Result<()> {
    let mut voice = Voice::default();
    let mut out = vec![];
    let bytes = audio(65535, 3, TONE);
    for _ in 0..2 {
        voice.accept(&bytes, 0, |block| out.extend_from_slice(block))?;
    }
    assert_eq!(out.len(), 8 * BLOCK);
    let wave = out
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]))
        .collect::<Vec<_>>();
    assert!(wave.iter().filter(|v| v.unsigned_abs() > 300).count() > 2400);
    Ok(())
}

#[test]
fn dictation_removes_muted_samples_and_rejects_bad_audio() -> Result<()> {
    let mut voice = Voice::default();
    let mut muted = Vec::new();
    voice.accept(&audio(5, 1, TONE), 0, |_| {})?;
    voice.accept(&audio(6, 1, TONE), 1, |b| muted.extend_from_slice(b))?;
    voice.accept(&audio(7, 3, &[0xb8, 0xff, 0xfe]), 2, |b| {
        muted.extend_from_slice(b)
    })?;
    assert!(muted.len() >= 8 * BLOCK);
    assert!(muted.iter().all(|v| *v == 0));
    let bytes = audio(11, 1, TONE);
    for end in 0..bytes.len() {
        assert!(voice.accept(&bytes[..end], 2, |_| panic!()).is_err());
    }
    assert!(
        voice
            .accept(&audio(11, 1, &[0xff, 0xff]), 2, |_| panic!())
            .is_err()
    );
    Ok(())
}

use crate::microphone::{
    doap,
    tests::{Radio, armed},
};
use std::process::Stdio;
use tokio::{
    io::AsyncReadExt,
    process::Command,
    sync::{mpsc, watch},
    time::{Duration, timeout},
};

#[tokio::test]
async fn hd_trial_reports_opus_during_speech_after_an_empty_frame() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    mic.offer_trial();
    let radio = Radio::default();
    let mut speech = Speech::new(&reusable_input(&mut mic));
    let (events, mut phases) = mpsc::channel(1);
    let (mut input, _reader) = recording_pipe()?;
    let session = async {
        peer.recv(&mut [0; 32]).await?;
        for (seq, data) in [(0, &[0xb8][..]), (1, TONE)] {
            peer.send(&[vec![0x1b, 33, 1], audio(seq, 1, data)].concat())
                .await?;
            let phase = timeout(Duration::from_secs(1), phases.recv())
                .await?
                .unwrap();
            assert_eq!(phase, Phase::Active);
            mic.advance(phase, &radio).await;
            assert_eq!(serde_json::to_value(&mic)?["hdMicTrial"]["opus"], seq == 1);
        }
        Ok::<_, anyhow::Error>(())
    };
    tokio::select! {
        result = session => result,
        result = speech.stream(&mut input, &events, &service) => anyhow::bail!("early end {result:?}"),
        () = tokio::time::sleep(Duration::from_secs(3)) => anyhow::bail!("missing dictation start"),
    }
}

#[tokio::test]
async fn hd_trial_keeps_decoding_while_the_first_notification_is_queued() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    mic.offer_trial();
    let mut speech = Speech::new(&reusable_input(&mut mic));
    let (events, mut phases) = mpsc::channel(1);
    let (mut input, _reader) = recording_pipe()?;
    let send = async {
        peer.recv(&mut [0; 32]).await?;
        peer.send(&[vec![0x1b, 33, 1], audio(0, 1, &[0xb8])].concat())
            .await?;
        peer.send(&packet(1, 1)).await?;
        peer.send(&packet(2, 1)).await?;
        peer.send(&[0x1b, 36, 1, 1, 0, 3, 0]).await?;
        Ok::<(), anyhow::Error>(())
    };
    timeout(Duration::from_secs(2), async {
        tokio::try_join!(send, speech.stream(&mut input, &events, &service))
    })
    .await??;
    assert_eq!(mic.stats.opus_frames.load(Relaxed), 3);
    mic.advance(phases.try_recv()?, &Radio::default()).await;
    assert_eq!(serde_json::to_value(&mic)?["hdMicTrial"]["opus"], true);
    Ok(())
}

#[tokio::test]
async fn dictation_sends_audio_and_hands_back_the_source_on_end() -> Result<()> {
    timeout(Duration::from_secs(5), exercise_reader(Recording::Voice)).await?
}

#[tokio::test]
async fn dictation_never_plays_unsolicited_speech_queued_before_start() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    peer.send(&packet(0, 3)).await?;
    assert!(service.begin().await.is_err());
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_only_retries_a_silent_start_once() -> Result<()> {
    timeout(Duration::from_secs(5), exercise_reader(Recording::Silent)).await?
}

#[tokio::test]
async fn dictation_respects_a_stop_before_first_audio() -> Result<()> {
    timeout(Duration::from_secs(5), exercise_reader(Recording::Stop)).await?
}

#[tokio::test]
async fn dictation_decode_error_after_a_gap_keeps_the_next_reader_eligible() -> Result<()> {
    timeout(Duration::from_secs(5), exercise_reader(Recording::BadGap)).await?
}

#[tokio::test]
async fn stale_dictation_audio_does_not_delay_hd_fallback() -> Result<()> {
    timeout(
        Duration::from_secs(5),
        exercise_reader(Recording::Duplicate),
    )
    .await?
}

#[derive(Clone, Copy, PartialEq)]
enum Recording {
    Voice,
    BadGap,
    Duplicate,
    Silent,
    Stop,
}

impl Recording {
    fn has_voice(self) -> bool {
        matches!(self, Self::Voice | Self::BadGap | Self::Duplicate)
    }
}

fn recording_pipe() -> Result<(ChildStdin, tokio::task::JoinHandle<Vec<u8>>)> {
    let mut pipe = Command::new("/bin/cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let input = pipe.stdin.take().unwrap();
    let mut out = pipe.stdout.take().unwrap();
    let reader = tokio::spawn(async move {
        let mut bytes = Vec::new();
        out.read_to_end(&mut bytes).await.unwrap();
        pipe.wait().await.unwrap();
        bytes
    });
    Ok((input, reader))
}

fn reusable_input(mic: &mut crate::microphone::Microphone) -> Capture {
    let (demand, requests) = watch::channel(None);
    mic.worker.as_mut().unwrap().demand = Some(requests);
    Capture::new("Test".into(), Some(demand), mic)
}

async fn exercise_reader(behavior: Recording) -> Result<()> {
    let voice = behavior.has_voice();
    let (service, peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    mic.offer_trial();
    let radio = Radio::default();
    let mut capture = reusable_input(&mut mic);
    capture.dictation = Some(("00:11:22:33:44:55".parse()?, "this".into()));
    let (events, mut phases) = mpsc::channel(1);
    let (mut input, reader) = recording_pipe()?;
    let worker = async move {
        handle_service(
            &mut input,
            (&events, Phase::Ready),
            &mut capture,
            Ok(Some(service)),
        )
        .await?;
        assert!(capture.dictation.is_some());
        Ok::<_, anyhow::Error>(capture.dictation_retry_at <= tokio::time::Instant::now())
    };
    let session = async {
        while let Some(phase) = phases.recv().await {
            mic.advance(phase, &radio).await;
        }
    };
    let peer_task = send_recording(&peer, behavior);
    let (capture, (), reply) = tokio::join!(worker, session, peer_task);
    assert_eq!(
        capture?, voice,
        "only a failed start should delay the next attempt"
    );
    reply?;
    assert_eq!(
        mic.stats.opus_errors.load(Relaxed),
        u64::from(behavior == Recording::BadGap)
    );
    assert_eq!(
        mic.stats.stalls.load(Relaxed),
        u64::from(behavior == Recording::Duplicate)
    );
    let state = serde_json::to_value(&mic)?;
    assert_eq!(state["hdMicTrial"]["opus"], voice);
    assert_eq!(state["hdMicTrial"]["aac"], false);
    let samples = reader.await?;
    let voiced = samples
        .chunks_exact(2)
        .filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300)
        .count();
    if voice {
        assert!(voiced > 1000);
    } else {
        assert_eq!(voiced, 0);
    }
    let mut expected = vec![doap::MODE_ON, doap::MODE_OFF];
    if behavior == Recording::Silent {
        expected.extend([doap::MODE_ON, doap::MODE_OFF]);
    }
    assert_eq!(*radio.sent.borrow(), expected);
    assert_eq!(serde_json::to_value(&mic)?["hdMic"], "ready");
    Ok(())
}

#[test]
fn dictation_waits_for_the_recorder_to_appear_on_its_own_input() -> Result<()> {
    crate::session::lifecycle::pulse::isolated(late_reader)
}

#[test]
fn dictation_recovers_on_a_later_recording_after_discovery_and_start_failures() -> Result<()> {
    crate::session::lifecycle::pulse::isolated(recover_dictation)
}

#[tokio::main(flavor = "current_thread")]
async fn recover_dictation() -> Result<()> {
    recorders("this")?;
    std::fs::write("app", "superwhisper-capture\n")?;
    let pair = bluer::Address([1; 6]);
    let (mut mic, mut packets) = armed();
    let mut capture = reusable_input(&mut mic);
    capture.dictation = Some((pair, "this".into()));
    let radio = Radio::default();
    let (events, mut phases) = mpsc::channel(1);
    let (mut input, reader) = recording_pipe()?;
    let session = async {
        while let Some(phase) = phases.recv().await {
            mic.advance(phase, &radio).await;
        }
    };
    let worker = async move {
        let idle = (&events, Phase::Ready);
        // No simulated channel exists for the first recording.
        capture.opened();
        assert!(capture.prepare(&mut input, idle, false).await?);
        let mut peers = doap::tests::peers();
        for recording in [Recording::Stop, Recording::Voice] {
            assert!(super::super::start(&mut packets, &events, &capture).await?);
            capture.mute.closed();
            events.send(Phase::Ready).await?;
            // Opening again immediately must go straight to AAC.
            capture.opened();
            assert!(capture.prepare(&mut input, idle, false).await?);
            assert!(peers.try_recv().is_err());
            tokio::time::pause();
            tokio::time::advance(Duration::from_secs(3)).await;
            // A retry by the same AAC reader must not switch modes.
            assert!(capture.prepare(&mut input, idle, true).await?);
            tokio::time::resume();
            assert!(peers.try_recv().is_err());
            capture.mute.closed();
            capture.opened();
            let headset = async {
                let (address, peer) = peers.recv().await.unwrap();
                assert_eq!(address, pair);
                doap::tests::table(&peer, 7).await;
                doap::tests::subscriptions(&peer).await?;
                send_recording(&peer, recording).await
            };
            let next = capture.prepare(&mut input, idle, false);
            let (fallback, ()) = timeout(Duration::from_secs(2), async {
                tokio::try_join!(next, headset)
            })
            .await
            .context("later recording did not retry dictation")??;
            assert!(fallback);
        }
        Ok::<_, anyhow::Error>(())
    };
    let (result, ()) = tokio::join!(worker, session);
    result?;
    assert!(reader.await?.iter().any(|&byte| byte != 0));
    use crate::microphone::{START, STOP};
    assert_eq!(
        *radio.sent.borrow(),
        [START, STOP, doap::MODE_ON, doap::MODE_OFF].repeat(2)
    );
    Ok(())
}

#[tokio::test]
async fn dictation_reuses_discovery_only_for_a_matching_reader() -> Result<()> {
    eligible_reader(false).await
}

#[tokio::test]
async fn dictation_replaces_a_stale_channel_for_the_first_matching_reader() -> Result<()> {
    eligible_reader(true).await
}

async fn eligible_reader(stale: bool) -> Result<()> {
    let Some((_bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let pair = bluer::Address([1; 6]);
    let (link, _control) = crate::bluetooth::Link::local(session.adapter("hci0")?.device(pair)?)?;
    let mut peers = doap::tests::peers();
    let (mut mic, _packets) = armed();
    mic.shutdown_link = Some(link);
    mic.dictation = true;
    let mut capture = reusable_input(&mut mic);
    let (_, peer) = timeout(Duration::from_secs(1), peers.recv())
        .await?
        .unwrap();
    doap::tests::table(&peer, 7).await;
    doap::tests::subscriptions(&peer).await?;
    if stale {
        peer.send(&[0x1b, 1, 1, 0]).await?;
    }

    crate::session::lifecycle::pulse::install(std::path::Path::new("."))?;
    recorders(&capture.dictation.as_ref().unwrap().1)?;
    let (events, mut phases) = mpsc::channel(1);
    let (mut input, reader) = recording_pipe()?;
    let radio = Radio::default();
    std::fs::write("app", "meeting\n")?;
    capture.opened();
    assert!(
        capture
            .prepare(&mut input, (&events, Phase::Ready), false)
            .await?
    );
    assert!(phases.try_recv().is_err());
    assert!(peer.try_recv(&mut [0; 16]).is_err());

    std::fs::write("app", "superwhisper-capture\n")?;
    let worker = async move {
        for _ in 0..2 {
            capture.opened();
            assert!(
                capture
                    .prepare(&mut input, (&events, Phase::Ready), false)
                    .await?
            );
            capture.mute.closed();
        }
        Ok::<_, anyhow::Error>(())
    };
    let session = async {
        while let Some(phase) = phases.recv().await {
            mic.advance(phase, &radio).await;
        }
    };
    let headset = record_then_switch_app(pair, peer, &mut peers, stale);
    let (done, (), sent) = timeout(Duration::from_secs(5), async {
        tokio::join!(worker, session, headset)
    })
    .await?;
    done?;
    sent?;
    assert!(peers.try_recv().is_err());
    assert_eq!(*radio.sent.borrow(), [doap::MODE_ON, doap::MODE_OFF]);
    assert!(reader.await?.iter().any(|&byte| byte != 0));
    Ok(())
}

async fn record_then_switch_app(
    pair: bluer::Address,
    peer: tokio::net::UnixDatagram,
    peers: &mut mpsc::UnboundedReceiver<(bluer::Address, tokio::net::UnixDatagram)>,
    stale: bool,
) -> Result<()> {
    let peer = if stale {
        let (address, fresh) = timeout(Duration::from_secs(1), peers.recv())
            .await?
            .unwrap();
        assert_eq!(address, pair);
        assert!(peer.try_recv(&mut [0; 16]).is_err());
        doap::tests::table(&fresh, 7).await;
        doap::tests::subscriptions(&fresh).await?;
        fresh
    } else {
        peer
    };
    send_recording(&peer, Recording::Voice).await?;
    // A new recording needs its own socket. Replace the eligible app
    // while that discovery runs. The second check must prevent MODE_ON.
    let (_, next) = peers.recv().await.unwrap();
    std::fs::write("app", "meeting\n")?;
    doap::tests::table(&next, 7).await;
    doap::tests::subscriptions(&next).await
}

fn recorders(instance: &str) -> Result<()> {
    std::fs::write("source", format!("{instance}\n"))?;
    std::fs::write(
        "pactl",
        r#"#!/bin/sh
case "$*" in
    '--format=json list sources')
        read id <source
        echo '[{"index":3,"properties":{"plasmapods.dictation":"old"}},{"index":9,"properties":{"plasmapods.dictation":"'"$id"'"}}]';;
    '--format=json list source-outputs')
        if [ ! -e queried ]; then : >queried; echo '[]'; exit 0; fi
        read name <app
        echo '[{"source":3,"corked":false,"properties":{"node.name":"meeting"}},{"source":9,"corked":false,"properties":{"node.name":"'"$name"'"}}]';;
    *) exit 1;;
esac
"#,
    )?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn late_reader() -> Result<()> {
    recorders("this")?;
    std::fs::write("app", "superwhisper-history\n")?;
    assert!(audio::dictation_recorder("this").await);
    assert!(!audio::dictation_recorder("old").await);
    assert!(!audio::dictation_recorder("unknown").await);
    let mut peers = doap::tests::peers();
    // Missing Opus is already conclusive during background preparation.
    let unsupported = Preparation::new("00:11:22:33:44:55".parse()?);
    let (_, peer) = peers.recv().await.unwrap();
    doap::tests::table(&peer, 9).await;
    tokio::select! {
        result = fallback(unsupported) => result?,
        _ = peers.recv() => anyhow::bail!("second discovery after Opus was ruled out"),
    }

    // A prepared channel that went stale still gets one fresh attempt.
    let pending = Preparation::new("00:11:22:33:44:55".parse()?);
    let (_, peer) = timeout(Duration::from_secs(1), peers.recv())
        .await?
        .unwrap();
    doap::tests::table(&peer, 7).await;
    doap::tests::subscriptions(&peer).await?;
    peer.send(&packet(0, 3)).await?;
    // If even a fresh channel has no matching codec, use regular HD.
    let reject = async {
        let (_, fresh) = peers.recv().await.unwrap();
        doap::tests::table(&fresh, 9).await;
        Ok::<_, anyhow::Error>(())
    };
    timeout(Duration::from_secs(1), async {
        tokio::try_join!(fallback(pending), reject)
    })
    .await??;
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    assert!(peers.try_recv().is_err());
    Ok(())
}

async fn fallback(preparing: Preparation) -> Result<()> {
    let (mut mic, mut packets) = armed();
    let radio = Radio::default();
    let mut capture = reusable_input(&mut mic);
    capture.dictation = Some(("00:11:22:33:44:55".parse()?, "this".into()));
    capture.preparing = Some(preparing);
    let (events, mut phases) = mpsc::channel(1);
    let (mut sink, reader) = recording_pipe()?;
    assert!(
        capture
            .prepare(&mut sink, (&events, Phase::Ready), false)
            .await?
    );
    assert!(capture.dictation.is_none(), "must not retry without Opus");
    let session = async {
        mic.advance(phases.recv().await.unwrap(), &radio).await;
    };
    let start = super::super::start(&mut packets, &events, &capture);
    let (accepted, ()) = tokio::join!(start, session);
    assert!(accepted?);
    assert_eq!(*radio.sent.borrow(), [crate::microphone::START]);
    drop(sink);
    assert!(reader.await?.iter().all(|&b| b == 0));
    Ok(())
}

#[tokio::test]
async fn dictation_does_not_drop_the_middle_of_the_opening_burst() -> Result<()> {
    timeout(Duration::from_secs(8), burst(Burst::Voice)).await?
}
#[tokio::test]
async fn dictation_end_immediately_after_the_burst_drains_the_last_word() -> Result<()> {
    timeout(Duration::from_secs(8), burst(Burst::End)).await?
}

#[tokio::test]
async fn dictation_stop_six_after_voice_drains_the_last_word() -> Result<()> {
    timeout(Duration::from_secs(8), burst(Burst::Six)).await?
}

#[tokio::test]
async fn dictation_late_unmute_during_a_slow_burst_discards_the_entire_burst() -> Result<()> {
    timeout(Duration::from_secs(8), burst(Burst::Slow)).await?
}

#[tokio::test(start_paused = true)]
async fn dictation_unmute_tolerates_batched_frames_and_bunched_notifications() -> Result<()> {
    for (count, delays) in [(2, [40, 40]), (1, [39, 1]), (1, [14, 26])] {
        let (mut speech, service) = muted_speech()?;
        let mut seq = 2;
        for delay in delays.into_iter().cycle().take(16) {
            tokio::time::advance(Duration::from_millis(delay)).await;
            speech.push(&packet(seq, count), &service, 0)?;
            seq += count;
        }
        assert!(
            speech.voice.decoder.is_some(),
            "unmute failed for {delays:?}"
        );
    }
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn dictation_two_pauses_in_a_burst_do_not_release_muted_audio() -> Result<()> {
    let (mut speech, service) = muted_speech()?;
    for (index, ms) in [20, 60, 60, 20, 20, 20, 20, 20, 20].into_iter().enumerate() {
        tokio::time::advance(Duration::from_millis(ms)).await;
        speech.push(&packet(2 + 3 * index as u16, 3), &service, 0)?;
        assert!(speech.voice.decoder.is_none(), "leaked audio at {index}");
    }
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn dictation_unstable_unmute_times_out_after_two_seconds() -> Result<()> {
    let (mut speech, service) = muted_speech()?;
    // Sequence 2 starts the clock. The next 29 intervals span 2030 ms.
    for seq in 2..=31 {
        tokio::time::advance(Duration::from_millis(70)).await;
        let pushed = speech.push(&packet(seq, 1), &service, 0);
        assert!(speech.voice.decoder.is_none(), "leaked audio at {seq}");
        if seq == 31 {
            assert_eq!(pushed.unwrap_err().to_string(), "Unstable dictation clock");
        } else {
            assert!(pushed?, "ignored frame {seq}");
        }
    }
    Ok(())
}

fn packet(seq: u16, count: u16) -> Vec<u8> {
    [vec![0x1b, 33, 1], audio(seq, count, TONE)].concat()
}

fn muted_speech() -> Result<(Speech, Arc<Service>)> {
    let (mic, _packets) = armed();
    let (service, _peer) = Service::simulated()?;
    let capture = Capture::new("Test".into(), None, &mic);
    let mut speech = Speech::new(&capture);
    speech.push(&packet(0, 1), &service, 0)?;
    mic.mute.set(true);
    speech.push(&packet(1, 1), &service, 0)?;
    mic.mute.set(false);
    Ok((speech, service))
}
#[tokio::test]
async fn dictation_unmuting_before_the_first_packet_discards_the_burst() -> Result<()> {
    timeout(Duration::from_secs(8), burst(Burst::Before)).await?
}
#[tokio::test]
async fn dictation_unmuting_between_packets_discards_the_entire_burst() -> Result<()> {
    timeout(Duration::from_secs(8), burst(Burst::During)).await?
}

#[derive(Clone, Copy, PartialEq)]
enum Burst {
    Voice,
    End,
    Six,
    Before,
    During,
    Slow,
}
async fn burst(case: Burst) -> Result<()> {
    let (service, peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    mic.mute
        .set(matches!(case, Burst::Before | Burst::During | Burst::Slow));
    let mute = mic.mute.clone();
    let radio = Radio::default();
    // Discovery took long enough that all 63 frames belong to this reader.
    let mut capture = reusable_input(&mut mic);
    capture.reader.0 -= Duration::from_millis(1300);
    let (events, mut phases) = mpsc::channel(1);
    let (mut input, reader) = recording_pipe()?;
    let worker =
        async move { record(&mut input, (&events, Phase::Ready), &capture, service).await };
    let session = async {
        while let Some(phase) = phases.recv().await {
            if case == Burst::Before {
                mic.mute.set(false);
            }
            mic.advance(phase, &radio).await;
        }
    };
    let send = send_burst(&peer, case, &mute);
    let (done, (), sent) = tokio::join!(worker, session, send);
    done?;
    sent?;
    let pcm = reader.await?;
    let count = pcm
        .chunks_exact(2)
        .filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300)
        .count();
    if matches!(case, Burst::Voice | Burst::End | Burst::Six) {
        assert!(count > 65000, "only {count} voiced samples");
    } else {
        assert_eq!(count, 0, "muted opening became audible");
    }
    Ok(())
}

async fn send_voice(peer: &tokio::net::UnixDatagram, behavior: Recording) -> Result<()> {
    for seq in 0..12 {
        peer.send(&packet(seq, 1)).await?;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    if behavior == Recording::Duplicate {
        // Three seconds without a new frame should end dictation.
        tokio::time::sleep(Duration::from_secs(2)).await;
        peer.send(&packet(11, 1)).await?;
    } else if behavior == Recording::BadGap {
        let mut data = vec![0x1b, 33, 1];
        data.extend(audio(22, 1, &[0xff]));
        peer.send(&data).await?;
    }
    Ok(())
}

async fn send_recording(peer: &tokio::net::UnixDatagram, behavior: Recording) -> Result<()> {
    let mut command = [0u8; 32];
    for _ in 0..if behavior == Recording::Silent { 2 } else { 1 } {
        let n = peer.recv(&mut command).await?;
        assert_eq!(&command[..n], &[82, 27, 1, 1, 0]);
        if behavior == Recording::Stop {
            peer.send(&[0x1b, 30, 1, 1, 0, 0]).await?;
            break;
        }
        if behavior.has_voice() {
            send_voice(peer, behavior).await?;
        }
        if behavior != Recording::Voice {
            let n = peer.recv(&mut command).await?;
            assert_eq!(&command[..n], &[82, 30, 1, 1, 0, 0]);
        }
        peer.send(&[0x1b, 36, 1, 1, 0, 3, 0]).await?;
    }
    Ok::<(), anyhow::Error>(())
}

async fn send_burst(
    peer: &tokio::net::UnixDatagram,
    case: Burst,
    mute: &crate::microphone::Mute,
) -> Result<()> {
    let mut buf = [0; 32];
    peer.recv(&mut buf).await?;
    let (delay, unmute_at) = match case {
        Burst::During => (10, Some(4)),
        Burst::Slow => (20, Some(12)),
        _ => (10, None),
    };
    for i in 0..21 {
        if unmute_at == Some(i) {
            mute.set(false);
        }
        peer.send(&packet(i * 3, 3)).await?;
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    if case == Burst::Six {
        peer.send(&[0x1b, 30, 1, 1, 0, 6]).await?;
        return Ok(());
    }
    let end = if case == Burst::End { 63 } else { 139 };
    for i in 63..end {
        let mut data = vec![0x1b, 33, 1];
        data.extend(audio(i, 1, &[0xb8, 0xff, 0xfe]));
        peer.send(&data).await?;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    peer.send(&[0x1b, 36, 1, 1, 0, 3, 0]).await?;
    Ok::<(), anyhow::Error>(())
}

#[test]
fn dictation_keeps_a_delayed_second_of_opus_after_a_stall() -> Result<()> {
    let now = Instant::now();
    let mut voice = Voice::default();
    let mut playout = Playout::for_dictation(now, now - Duration::from_secs(2));
    playout.steady(now);
    let tag = Tag {
        kind: super::super::Block::Decoded,
        mute: 0,
    };
    voice.accept(&audio(0, 6, TONE), 0, |pcm| {
        playout.push_decoded((pcm, tag), 0, now);
    })?;
    for _ in 0..16 {
        playout.next(0, now).unwrap();
    }
    let now = now + Duration::from_secs(1);
    playout.next(0, now).unwrap();
    let mut waiting = 0;
    let mut voiced = 0;
    // Ten batches of five 20 ms frames, draining after each notification.
    for seq in (6..56).step_by(5) {
        voice.accept(&audio(seq, 5, TONE), 0, |pcm| {
            playout.push_decoded((pcm, tag), waiting, now);
        })?;
        while let Some(pcm) = playout.next(waiting, now) {
            waiting += pcm.len() as u64;
            voiced += usize::from(pcm.iter().any(|&v| v != 0));
        }
    }
    while playout.pending() {
        let block = playout.next(0, now + Duration::from_millis(100)).unwrap();
        voiced += usize::from(block.iter().any(|&v| v != 0));
    }
    assert_eq!(voiced, 133);
    Ok(())
}

#[tokio::test]
async fn duplicated_frame_keeps_the_opening_burst_buffered() -> Result<()> {
    let (mic, _packets) = armed();
    let (service, _peer) = Service::simulated()?;
    let capture = Capture::new("Test".into(), None, &mic);
    let mut speech = Speech::new(&capture);
    speech.push(&packet(0, 2), &service, 0)?;
    assert!(speech.playout.opening());
    speech.push(&packet(1, 1), &service, 0)?;
    assert!(
        speech.playout.opening(),
        "stale frame cut the opening short"
    );
    speech.push(&packet(2, 1), &service, 0)?;
    assert!(!speech.playout.opening());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn hd_diagnostics_count_only_expired_dictation_starts() -> Result<()> {
    for removed in [false, true] {
        let (mut mic, _packets) = armed();
        let capture = reusable_input(&mut mic);
        let (service, _peer) = Service::simulated()?;
        let (events, mut rx) = mpsc::channel(2);
        let (mut input, _reader) = super::super::Input::pipe()?;
        let request = record(&mut input, (&events, Phase::Ready), &capture, service);
        let session = async {
            assert_eq!(rx.recv().await, Some(Phase::Starting));
            if removed {
                mic.report_worn(Some(0));
            }
            assert_eq!(rx.recv().await, Some(Phase::Ready));
        };
        let (heard, ()) = tokio::join!(request, session);
        assert!(!heard?);
        assert_eq!(
            mic.stats.startup_timeouts.load(Relaxed),
            u64::from(!removed)
        );
    }
    Ok(())
}

#[tokio::test]
async fn dictation_propagates_pipewire_failure_instead_of_falling_back() -> Result<()> {
    let pair: bluer::Address = "00:11:22:33:44:55".parse()?;

    // Bug case: PipeWire closes while Speech::stream is running.
    let (mut mic, _packets) = armed();
    let mut capture = reusable_input(&mut mic);
    capture.dictation = Some((pair, "dictation".into()));
    let (service, peer) = Service::simulated()?;
    let radio = Radio::default();
    let (events, mut phases) = mpsc::channel(2);
    let (mut input, reader) = super::super::Input::pipe()?;
    let worker = async {
        let result = handle_service(
            &mut input,
            (&events, Phase::Ready),
            &mut capture,
            Ok(Some(service)),
        )
        .await;
        drop(events);
        result
    };
    let session = async {
        let mut seen = Vec::new();
        while let Some(phase) = phases.recv().await {
            seen.push(phase);
            mic.advance(phase, &radio).await;
        }
        seen
    };
    let headset = async {
        let mut command = [0u8; 32];
        let n = peer.recv(&mut command).await?;
        assert_eq!(&command[..n], &[82, 27, 1, 1, 0]);
        // Close the PipeWire read end once Speech::stream is active, then send
        // one frame so the next write hits the closed pipe.
        drop(reader);
        peer.send(&packet(0, 1)).await?;
        Ok::<_, anyhow::Error>(())
    };
    let (result, seen, sent) = timeout(Duration::from_secs(3), async {
        tokio::join!(worker, session, headset)
    })
    .await?;
    sent?;
    let error = result.expect_err("PipeWire failure was swallowed during dictation");
    assert!(
        error.to_string().contains("PipeWire input closed"),
        "unexpected error: {error:#}"
    );
    assert!(
        capture.dictation.is_some(),
        "PipeWire failure disabled dictation"
    );
    assert_eq!(seen, vec![Phase::Starting, Phase::Active]);
    assert!(capture.demand.as_ref().unwrap().borrow().is_none());
    Ok(())
}

#[tokio::test]
async fn dictation_falls_back_when_doap_start_fails() -> Result<()> {
    let pair: bluer::Address = "00:11:22:33:44:55".parse()?;
    let (mut mic, _packets) = armed();
    let radio = Radio::default();
    for phase in [Phase::Starting, Phase::Active, Phase::Standby] {
        mic.advance(phase, &radio).await;
    }
    let mut capture = reusable_input(&mut mic);
    capture.reused = true;
    capture.dictation = Some((pair, "dictation".into()));
    let (service, peer) = Service::simulated()?;
    drop(peer);
    let (events, mut phases) = mpsc::channel(2);
    let (mut input, _reader) = recording_pipe()?;
    let worker = async {
        let result = handle_service(
            &mut input,
            (&events, Phase::Ready),
            &mut capture,
            Ok(Some(service)),
        )
        .await;
        drop(events);
        result
    };
    let session = async {
        let mut seen = Vec::new();
        while let Some(phase) = phases.recv().await {
            seen.push(phase);
            mic.advance(phase, &radio).await;
        }
        seen
    };
    let (result, seen) = timeout(Duration::from_secs(3), async {
        tokio::join!(worker, session)
    })
    .await?;
    result?;
    assert!(!capture.reused, "dictation stopped the standby stream");
    use crate::microphone::{START, STOP};
    assert_eq!(
        *radio.sent.borrow(),
        [START, STOP, doap::MODE_ON, doap::MODE_OFF]
    );
    assert!(capture.dictation.is_some());
    assert!(capture.dictation_retry_at > tokio::time::Instant::now());
    assert_eq!(seen, vec![Phase::Starting, Phase::Ready]);
    Ok(())
}
