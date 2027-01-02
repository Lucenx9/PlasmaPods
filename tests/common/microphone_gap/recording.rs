use super::*;

// Keep the app reading throughout a gap. Inspect the samples between phases.
pub(super) fn record(
    reader: &mut Child,
) -> (tokio::task::JoinHandle<()>, impl FnMut() -> Vec<u8> + use<>) {
    let mut out = reader.stdout.take().unwrap();
    let (heard, mut samples) = mpsc::unbounded_channel();
    let recording = tokio::spawn(async move {
        let mut block = [0; 1024];
        loop {
            match out.read_exact(&mut block).await {
                Ok(_) => heard.send(block).unwrap(),
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(error) => panic!("Failed to read microphone samples: {error}"),
            }
        }
    });
    let drain = move || {
        std::iter::from_fn(|| samples.try_recv().ok())
            .flatten()
            .collect::<Vec<u8>>()
    };
    (recording, drain)
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn same_reader_gets_voice_after_a_radio_gap() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = armed(&radio).await?;
    let input = mic.worker.as_ref().unwrap().input.clone();
    let mut reader = consumer(48000).await?;
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    let (recording, mut drain) = record(&mut reader);

    // A brief gap needs no restart. Only the resumed stream supplies the tone.
    stream(input.clone(), 40).await?;
    expect_phase(&mut mic, &radio, Phase::Active).await?;
    let early = timeout(Duration::from_millis(600), mic.changed()).await;
    assert!(early.is_err(), "{early:?} during a brief gap");
    send_tone(&input, 0, 0).await?;
    sleep(Duration::from_millis(300)).await;
    check_tone(&drain(), 48000)?;
    mic.mute.set(true);
    timeout(
        Duration::from_millis(1800),
        expect_phase(&mut mic, &radio, Phase::Ready),
    )
    .await??;
    assert_eq!(*radio.sent.borrow(), [START, STOP]);
    let stopped = Instant::now();
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    assert!(stopped.elapsed() >= Duration::from_millis(900));
    assert!(mic.mute.get());
    send_tone(&input, 0, mic.mute.changes()).await?;
    expect_phase(&mut mic, &radio, Phase::Active).await?;
    sleep(Duration::from_millis(300)).await;
    let muted = drain();
    assert!(muted.len() > 96000);
    assert!(
        muted
            .chunks_exact(2)
            .all(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() < 100)
    );
    mic.mute.set(false);
    send_tone(&input, 0, mic.mute.changes()).await?;

    // Real audio restored both retries. A permanent loss still closes the input.
    for _ in 0..2 {
        expect_phase(&mut mic, &radio, Phase::Ready).await?;
        expect_phase(&mut mic, &radio, Phase::Starting).await?;
    }
    expect_phase(&mut mic, &radio, Phase::NoAudio).await?;
    assert_eq!(*radio.sent.borrow(), [START, STOP].repeat(4));
    assert!(mic.worker.is_none());
    reader.kill().await?;
    recording.await?;
    check_tone(&drain(), 48000)
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn a_mute_sends_silence_until_it_ends() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = armed(&radio).await?;
    let input = mic.worker.as_ref().unwrap().input.clone();
    let mut reader = consumer(48000).await?;
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    let mute = mic.mute.clone();
    let (recording, mut drain) = record(&mut reader);
    for muted in [true, false, true] {
        mute.set(muted);
        send_tone(&input, 0, mute.changes()).await?;
        assert_eq!(silent(&mut drain).await, muted);
    }
    expect_phase(&mut mic, &radio, Phase::Active).await?;
    reader.kill().await?;
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    recording.await?;
    Ok(())
}

// Lets the buffer drain before judging this part of the recording.
async fn silent(drain: &mut impl FnMut() -> Vec<u8>) -> bool {
    sleep(Duration::from_millis(400)).await;
    let samples = drain();
    let peak = samples
        .chunks_exact(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs());
    peak.max().expect("the app got no samples") < 100
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn the_mixer_and_plasmapods_share_one_mute() -> Result<()> {
    let _bus = lab().await?;
    let radio = Radio::default();
    let mut mic = armed(&radio).await?;
    let input = mic.worker.as_ref().unwrap().input.clone();
    let mut reader = consumer(48000).await?;
    expect_phase(&mut mic, &radio, Phase::Starting).await?;
    let mute = mic.mute.clone();
    let (recording, mut drain) = record(&mut reader);
    for (in_mixer, muted) in [(true, true), (false, false), (false, true), (true, false)] {
        if in_mixer {
            let props = format!("{{ mute = {muted} }}");
            let set = ["set-param", "PlasmaPods_HD", "Props", &props];
            ensure!(
                Command::new("pw-cli")
                    .args(set)
                    .output()
                    .await?
                    .status
                    .success()
            );
        } else {
            mute.press();
        }
        mutes_agree(&mute, muted)
            .await
            .with_context(|| format!("in the mixer: {in_mixer}, muted: {muted}"))?;
        drain();
        send_tone(&input, 0, mute.changes()).await?;
        assert_eq!(silent(&mut drain).await, muted);
    }
    expect_phase(&mut mic, &radio, Phase::Active).await?;
    reader.kill().await?;
    recording.await?;

    // Stereo can drop and return during a muted call.
    mute.set(true);
    mic.stop(&radio).await;
    mic.worker = Some(Worker::new("AirPods".into(), None, true, &mic));
    expect_phase(&mut mic, &radio, Phase::Ready).await?;
    mutes_agree(&mute, true).await?;
    // The mute can expire before another app opens the input.
    mute.set(false);
    mutes_agree(&mute, false).await
}

async fn mutes_agree(mute: &crate::microphone::Mute, muted: bool) -> Result<()> {
    let agree = async {
        while mute.get() != muted || mixer_mute().await? != muted {
            sleep(Duration::from_millis(20)).await;
        }
        Ok(())
    };
    timeout(Duration::from_secs(2), agree).await?
}

// The input's own mute, as a mixer sees it. The client that owns it has the same properties.
async fn mixer_mute() -> Result<bool> {
    let objects = Command::new("pw-dump").output().await?;
    let objects: Vec<serde_json::Value> = serde_json::from_slice(&objects.stdout)?;
    let mut nodes = objects
        .iter()
        .filter(|object| object["type"] == "PipeWire:Interface:Node")
        .map(|node| &node["info"]);
    let source = nodes
        .find(|node| node["props"]["node.name"] == "PlasmaPods_HD")
        .context("No input")?;
    source["params"]["Props"][0]["mute"]
        .as_bool()
        .context("No mute")
}
