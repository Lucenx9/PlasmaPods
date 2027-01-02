use super::*;

#[test]
fn decoder_history_stops_at_each_mute_boundary() -> Result<()> {
    let mut voice = Voice::new()?;
    let mut peak = |unit: &[u8], mute| {
        let mut level = 0;
        voice.visit(&aac(0, mute, &[unit]), |pcm, _| {
            level = pcm
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| i16::from_le_bytes(*p).unsigned_abs())
                .max()
                .unwrap();
        })?;
        Ok::<_, anyhow::Error>(level)
    };
    assert!(peak(TONE, 0)? > 7000);
    // Same generation retains the filterbank overlap.
    assert!(peak(SILENT, 0)? > 7000);
    for (before, after) in [(0, 1), (1, 2), (2, 4)] {
        assert!(peak(TONE, before)? > 7000);
        assert_eq!(peak(SILENT, after)?, 0);
    }
    Ok(())
}

const DAMAGED: &[u8] = &[1, 1]; // Correct length, truncated AAC payload.
const SILENT: &[u8] = &[6, 0, 0, 0, 0, 0, 0];

fn aac(start: u32, mute: u64, units: &[&[u8]]) -> Packet {
    let mut packet = framing::AUDIO.to_vec();
    packet.resize(22, 0);
    for (stamp, unit) in (start..).zip(units) {
        packet.extend((stamp * 180).to_le_bytes());
        packet.extend(*unit);
    }
    Packet::new(packet, mute)
}

#[test]
fn one_damaged_unit_keeps_timing_and_restarts_the_decoder() -> Result<()> {
    let mut voice = Voice::new()?;
    let mut sound = Vec::new();
    for packet in [
        aac(0, 2, &[TONE, TONE]),
        aac(2, 2, &[TONE, DAMAGED]),
        // A gap here must not cause the damaged unit to be repeated.
        aac(6, 2, &[SILENT, TONE, DAMAGED, TONE]),
    ] {
        voice.visit(&packet, |pcm, tag| {
            assert_eq!(tag.mute, 2);
            assert_ne!(tag.kind, Block::Repeat);
            sound.push(pcm.iter().any(|&b| b != 0));
        })?;
    }
    assert_eq!(sound, [true, true, true, false, false, true, false, true]);
    assert_eq!((voice.losses.units, voice.losses.repeats), (6, 0));
    Ok(())
}

#[test]
fn longer_damage_recovers_on_the_same_decoder_path() -> Result<()> {
    let mut voice = Voice::new()?;
    let mut blocks = 0;
    for packet in [
        aac(0, 0, &[TONE]),
        aac(1, 0, &[DAMAGED; 4]),
        aac(5, 0, &[DAMAGED; 4]),
        // No overlap from the tone, then real voice on a fresh decoder.
        aac(9, 0, &[SILENT, TONE]),
        aac(11, 0, &[DAMAGED; 4]),
        aac(15, 0, &[DAMAGED; 4]),
        aac(19, 0, &[DAMAGED, SILENT, TONE]),
    ] {
        voice.visit(&packet, |pcm, tag| {
            assert_ne!(tag.kind, Block::Repeat);
            let voiced = pcm.iter().any(|&b| b != 0);
            assert_eq!(voiced, matches!(blocks, 0 | 10 | 21), "block {blocks}");
            blocks += 1;
        })?;
    }
    assert_eq!(blocks, 22);
    assert_eq!((voice.losses.units, voice.losses.repeats), (5, 0));
    Ok(())
}

#[test]
fn damaged_blocks_after_a_gap_leave_room_for_the_next_words() -> Result<()> {
    let mut voice = Voice::new()?;
    let start = Instant::now();
    let mut audio = Playout::new(start);
    voice.visit(&aac(0, 0, &[TONE]), |pcm, tag| {
        audio.push_decoded((pcm, tag), 0, start);
    })?;
    let resumed = start + Duration::from_millis(300);
    audio.next(0, resumed).unwrap(); // First word.
    audio.next(0, resumed).unwrap(); // Fade after the gap.
    for (stamp, unit) in [(1, DAMAGED), (5, DAMAGED), (9, TONE), (13, TONE)] {
        voice.visit(&aac(stamp, 0, &[unit; 4]), |pcm, tag| {
            audio.push_decoded((pcm, tag), 0, resumed);
        })?;
    }
    let now = resumed + Duration::from_millis(95);
    let mut voiced = 0;
    for _ in 0..16 {
        if let Some(pcm) = audio.next(0, now) {
            voiced += usize::from(pcm[BLOCK / 2..].iter().any(|&b| b != 0));
        }
    }
    assert_eq!(voiced, 8);
    Ok(())
}

#[test]
fn a_damaged_start_or_unmute_cannot_replay_voice() -> Result<()> {
    let mut voice = Voice::new()?;
    for mute in [0, 2] {
        let mut sound = Vec::new();
        voice.visit(&aac(0, mute, &[DAMAGED, SILENT, TONE]), |pcm, _| {
            sound.push(pcm.iter().any(|&b| b != 0));
        })?;
        assert_eq!(sound, [false, false, true]);
    }
    Ok(())
}

#[test]
fn malformed_framing_still_stops_capture() -> Result<()> {
    let next = aac(1, 0, &[TONE, &[2, 1]]);
    for before in [None, Some(aac(0, 0, &[TONE]))] {
        let mut voice = Voice::new()?;
        if let Some(packet) = before {
            voice.visit(&packet, |_, _| {})?;
        }
        let count = voice.losses.units;
        assert!(
            voice
                .visit(&next, |_, _| panic!("unexpected audio"))
                .is_err()
        );
        assert_eq!(voice.losses.units, count);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn unmuting_silence_cannot_replay_the_decoders_overlap() -> Result<()> {
    let _bus = lab().await?;
    let (input, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(1);
    let (demand, requested) = watch::channel(None);
    let capture = worn(Some(demand));
    let mute = capture.mute.clone();
    mute.set(true);
    let worker = tokio::spawn(run(packets, events, None, capture));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    let mut reader = consumer(64000).await?;
    assert_eq!(phases.recv().await, Some(Phase::Starting));
    requested.borrow().as_ref().unwrap().notify_one();
    let mut out = reader.stdout.take().unwrap();
    let recording = tokio::spawn(async move {
        let mut pcm = Vec::new();
        out.read_to_end(&mut pcm).await.map(|_| pcm)
    });
    send_tone(&input, 0, mute.changes()).await?;
    assert_eq!(phases.recv().await, Some(Phase::Active));
    mute.set(false);
    // Every unit after unmute is silent. Any sound must be from the mute.
    for _ in 0..48 {
        input.send(aac(0, mute.changes(), &[SILENT])).await?;
        sleep(CADENCE).await;
    }
    sleep(Duration::from_millis(250)).await;
    reader.kill().await?;
    let output = recording.await??;
    assert!(output.len() > 2 * 64000);
    let peak = output
        .chunks_exact(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
        .max()
        .unwrap();
    assert!(peak < 100, "muted tone reached the next block: {peak}");
    worker.abort();
    Ok(())
}

// A lost packet must not shorten the voice around it.
#[test]
fn a_lost_packet_is_filled_with_the_last_unit() -> Result<()> {
    let mut voice = Voice::new()?;
    let mut sent = 0;
    for packet in [
        aac(0, 0, &[SILENT; 4]),
        aac(4, 0, &[SILENT, SILENT, SILENT, TONE]),
        aac(12, 0, &[SILENT; 4]),
    ] {
        voice.visit(&packet, |pcm, tag| {
            if tag.kind == Block::Repeat {
                assert!(pcm.iter().any(|&b| b != 0));
            }
            assert_eq!(tag.kind == Block::Repeat, (8..12).contains(&sent));
            sent += 1;
        })?;
    }
    assert_eq!(sent, 16);
    assert_eq!((voice.losses.units, voice.losses.repeats), (12, 4));
    Ok(())
}

#[test]
fn a_repeat_never_crosses_a_mute() -> Result<()> {
    for (before, after) in [(0, 1), (1, 2), (0, 2)] {
        let mut voice = Voice::new()?;
        for (start, mute) in [(0, before), (4, before), (12, after)] {
            voice.visit(&aac(start, mute, &[TONE; 4]), |_, tag| {
                assert_eq!((tag.kind, tag.mute), (Block::Decoded, mute));
            })?;
        }
        assert_eq!((voice.losses.units, voice.losses.repeats), (12, 0));
    }
    Ok(())
}

fn voiced_samples(packet: &Packet, current: u64) -> Result<usize> {
    let now = Instant::now();
    let mut playout = Playout::new(now);
    playout.set_mute(current);
    Voice::new()?.visit(packet, |pcm, tag| {
        playout.push_decoded((pcm, tag), 0, now);
    })?;
    let pcm = playout.next(0, now + Duration::from_millis(100)).unwrap();
    Ok(pcm
        .chunks_exact(2)
        .filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300)
        .count())
}

#[tokio::test]
async fn unread_audio_while_the_session_is_busy_is_not_a_radio_stall() -> Result<()> {
    let Some((_bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let (link, peer) = crate::bluetooth::Link::local(device)?;
    let (mut mic, mut packets) = crate::microphone::tests::armed();
    mic.shutdown_link = Some(link.clone());
    mic.phase = Some(Phase::Active);
    let (events, _phases) = mpsc::channel(1);
    let (demand, _request) = watch::channel(None);
    let capture = Capture::new("Lab".into(), Some(demand), &mic);
    tokio::time::pause();
    peer.send(&aac(2, 0, &[DAMAGED]).audio)?;
    peer.send(&aac(3, 0, &[TONE]).audio)?;
    peer.send(&[4, 0, 4, 0, 4, 0, 0])?;
    let busy = async {
        // The session waits up to two seconds for a media player.
        sleep(Duration::from_secs(2)).await;
        mic.input().control(&link, &mut [0; 1024]).await
    };
    let mut voice = Voice::new()?;
    voice.visit(&aac(0, 0, &[TONE, DAMAGED]), |_, _| {})?;
    let read = async {
        let first = voice.receive(&mut packets, &events, &capture).await?;
        voice.visit(&first.context("false radio stall")?, |_, _| {})?;
        voice.receive(&mut packets, &events, &capture).await
    };
    // Let the reader drain the one-slot test channel between packets.
    let (packet, report) = tokio::join!(biased; read, busy);
    assert_eq!(report?, Some(7));
    assert!(voiced_samples(&packet?.context("false radio stall")?, 0)? > 300);
    // A queued control report alone cannot postpone recovery indefinitely.
    peer.send(&[4, 0, 4, 0, 4, 0, 0])?;
    let before = tokio::time::Instant::now();
    assert!(
        next_packet(&mut packets, &events, &capture, false)
            .await?
            .is_none()
    );
    assert!((3000..=3001).contains(&before.elapsed().as_millis()));
    Ok(())
}

#[tokio::test]
async fn unread_socket_audio_stays_with_the_previous_reader() -> Result<()> {
    use crate::bluetooth::Link;
    use crate::microphone::tests::armed;
    let Some((_bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    let (link, peer) = Link::local(device)?;
    let (mut mic, mut packets) = armed();
    mic.shutdown_link = Some(link.clone());
    let (events, phases) = mpsc::channel(1);
    mic.worker.as_mut().unwrap().events = phases;
    let (demand, request) = watch::channel(None);
    mic.worker.as_mut().unwrap().demand = Some(request);
    let mut capture = Capture::new("Lab".into(), Some(demand.clone()), &mic);
    let mut frame = [0; 1024];
    let tone = aac(0, 0, &[TONE]);
    let marker = [4, 0, 4, 0, 4, 0, 0];
    for (report, previous) in [(false, false), (true, false), (true, true)] {
        // The session was busy when the previous app closed.
        if previous {
            peer.send(&tone.audio)?;
        }
        if report {
            peer.send(&marker)?;
        }
        capture.mute.closed();
        demand.send_replace(None);
        mic.advance(Phase::Ready, &link).await;
        capture.opened();
        let mut reports = 0;
        let session = async {
            while !mic.requested() {
                let input = mic.input();
                tokio::select! {
                    biased;
                    phase = mic.changed() => {
                        assert_eq!(phase, Phase::Starting);
                        mic.advance(phase, &link).await;
                    }
                    n = input.control(&link, &mut frame) => {
                        assert_eq!(n?, Some(marker.len()));
                        reports += 1;
                    }
                }
            }
            Ok::<_, anyhow::Error>(())
        };
        let open = start(&mut packets, &events, &capture);
        let (started, done) = timeout(Duration::from_secs(2), async {
            tokio::join!(open, session)
        })
        .await?;
        done?;
        assert!(started?);
        assert!(packets.is_empty(), "old voice reached the next reader");
        assert_eq!(reports, usize::from(report), "START overtook the report");
        // The first fresh packet arrives immediately after START.
        peer.send(&tone.audio)?;
        peer.send(&marker)?;
        mic.input().control(&link, &mut frame).await?;
        let fresh = voiced_samples(&packets.try_recv().unwrap(), mic.mute.changes())?;
        assert!(fresh > 300, "voiced={fresh}");
        mic.advance(Phase::Active, &link).await;
    }
    Ok(())
}

#[tokio::test]
async fn hd_diagnostics_separate_repeated_and_damaged_aac() -> Result<()> {
    let mut capture = worn(None);
    let (mut output, _input) = Input::pipe()?;
    let (tx, mut packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(2);
    let send = async {
        assert_eq!(phases.recv().await, Some(Phase::Starting));
        for packet in [
            aac(0, 0, &[TONE, TONE]),
            aac(2, 0, &[TONE, TONE]),
            aac(6, 0, &[TONE, DAMAGED]),
            aac(8, 0, &[DAMAGED; 4]),
            aac(12, 0, &[DAMAGED; 4]),
            aac(16, 0, &[TONE]),
            aac(17, 0, &[&[2, 1]]),
        ] {
            tx.send(packet).await.unwrap();
        }
    };
    let (result, ()) = tokio::join!(
        transfer(&mut output, &mut packets, &events, &mut capture),
        send
    );
    assert!(result.is_err());
    let stats = capture.stats;
    assert_eq!(stats.aac_units.load(Relaxed), 6);
    assert_eq!(stats.aac_repeats.load(Relaxed), 2);
    assert_eq!(stats.aac_damaged.load(Relaxed), 9);
    assert_eq!(stats.aac_errors.load(Relaxed), 1);
    Ok(())
}

#[tokio::test]
async fn hd_diagnostics_retain_last_pcm_when_another_reader_opens_immediately() -> Result<()> {
    use crate::microphone::tests::{Radio, armed};
    let (mut mic, _rx) = armed();
    let mut capture = Capture::new("Test".into(), None, &mic);
    capture.opened();
    let start = capture.reader.0;
    let mut audio = Playout::new(start).with_capture(&capture);
    audio.push(&[1; BLOCK], 0, start);
    audio.next(0, start + Duration::from_millis(95)).unwrap();
    // Ready is queued but has not reached the session yet.
    capture.opened();
    mic.advance(Phase::Ready, &Radio::default()).await;
    assert_eq!(serde_json::to_value(mic)?["hdMicStats"]["firstPcmMs"], 95);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn sustained_damage_requests_recovery_without_false_activation() -> Result<()> {
    let mut capture = worn(None);
    let (mut output, _input) = Input::pipe()?;
    let (tx, mut packets) = mpsc::channel(2);
    let opened = tokio::time::Instant::now();
    let (events, mut phases) = mpsc::channel(2);
    let send = async {
        assert_eq!(phases.recv().await, Some(Phase::Starting));
        tx.try_send(aac(0, 0, &[DAMAGED; 8])).unwrap();
        sleep(Duration::from_millis(900)).await;
        tx.try_send(aac(8, 0, &[DAMAGED; 8])).unwrap();
    };
    let (result, ()) = tokio::join!(
        transfer(&mut output, &mut packets, &events, &mut capture),
        send
    );
    assert_eq!(result?, Phase::NoAudio);
    assert!(phases.is_empty());
    assert_eq!(opened.elapsed(), Duration::from_secs(1));
    assert!(!capture.stats.played.load(Relaxed));
    assert_eq!(capture.stats.aac_units.load(Relaxed), 0);
    assert_eq!(capture.stats.aac_errors.load(Relaxed), 1);
    Ok(())
}
