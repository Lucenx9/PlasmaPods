use super::*;

#[test]
fn decoder_history_stops_at_each_mute_boundary() -> Result<()> {
    let mut voice = Voice::new()?;
    let mut peak = |unit: &[u8], mute| {
        let mut bytes = framing::AUDIO.to_vec();
        bytes.resize(26, 0);
        bytes.extend(unit);
        let mut level = 0;
        voice.visit(&Packet::new(bytes, mute), |decoder, data, _| {
            let pcm = decode(decoder, data)?;
            level = pcm
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| i16::from_le_bytes(*p).unsigned_abs())
                .max()
                .unwrap();
            Ok(())
        })?;
        Ok::<_, anyhow::Error>(level)
    };
    let silence = &[6, 0, 0, 0, 0, 0, 0];
    assert!(peak(TONE, 0)? > 7000);
    // Same generation retains the filterbank overlap.
    assert!(peak(silence, 0)? > 7000);
    for (before, after) in [(0, 1), (1, 2), (2, 4)] {
        assert!(peak(TONE, before)? > 7000);
        assert_eq!(peak(silence, after)?, 0);
    }
    Ok(())
}

#[test]
fn rejects_a_damaged_packet_and_counts_only_decoded_units() -> Result<()> {
    let mut packet = framing::AUDIO.to_vec();
    packet.resize(22, 0);
    packet.extend([0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0]);
    let mut voice = Voice::new()?;
    let mut read = |packet: &Packet| {
        voice.visit(packet, |decoder, unit, _| {
            let pcm = decode(decoder, unit)?;
            assert!(pcm.iter().all(|&b| b == 0));
            Ok(())
        })
    };
    assert!(read(&Packet::new(packet.clone(), 0)).is_err());
    packet.pop();
    assert!(read(&Packet::new(packet, 0)).is_err());
    assert_eq!(voice.losses.units, 1);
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
        let mut packet = framing::AUDIO.to_vec();
        packet.resize(22, 0);
        packet.extend([0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0]);
        input.send(Packet::new(packet, mute.changes())).await?;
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
#[test]
fn a_lost_packet_is_filled_with_the_last_unit() -> Result<()> {
    let mut voice = Voice::new()?;
    let mut sent = Vec::new();
    for start in [0, 4, 12] {
        voice.visit(&numbered(start, 0), |_, unit, tag| {
            sent.push((unit[0], tag.repeat));
            Ok(())
        })?;
    }
    let expected: Vec<_> = (0..8)
        .chain([7; 4])
        .chain(12..16)
        .enumerate()
        .map(|(i, n)| (n, (8..12).contains(&i)))
        .collect();
    assert_eq!(sent, expected);
    assert_eq!((voice.losses.units, voice.losses.repeats), (12, 4));
    Ok(())
}

#[test]
fn a_repeat_never_crosses_a_mute() -> Result<()> {
    for (before, after) in [(0, 1), (1, 2), (0, 2)] {
        let mut voice = Voice::new()?;
        for (start, mute) in [(0, before), (4, before), (12, after)] {
            voice.visit(&numbered(start, mute), |_, _, tag| {
                assert_eq!((tag.repeat, tag.mute), (false, mute));
                Ok(())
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
    Voice::new()?.visit(packet, |decoder, unit, tag| {
        let pcm = decode(decoder, unit)?;
        playout.push_decoded((&pcm, tag), 0, now);
        Ok(())
    })?;
    let pcm = playout.next(0, now + Duration::from_millis(100)).unwrap();
    Ok(pcm
        .chunks_exact(2)
        .filter(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() > 300)
        .count())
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
    let mut tone = framing::AUDIO.to_vec();
    tone.resize(26, 0);
    tone.extend(TONE);
    let marker = [4, 0, 4, 0, 4, 0, 0];
    for (report, previous) in [(false, false), (true, false), (true, true)] {
        // The session was busy when the previous app closed.
        if previous {
            peer.send(&tone)?;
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
        peer.send(&tone)?;
        peer.send(&marker)?;
        mic.input().control(&link, &mut frame).await?;
        let fresh = voiced_samples(&packets.try_recv().unwrap(), mic.mute.changes())?;
        assert!(fresh > 300, "voiced={fresh}");
        mic.advance(Phase::Active, &link).await;
    }
    Ok(())
}
