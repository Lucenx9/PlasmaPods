use super::*;
use crate::measure::{latency, resources};

#[tokio::test]
#[ignore = "requires scripts/mic-lab --benchmark"]
async fn microphone_activation_and_reuse() -> Result<()> {
    let _bus = lab().await?;
    let cycles: usize = std::env::var("PLASMAPODS_MIC_CYCLES").map_or(Ok(1_000), |n| n.parse())?;
    ensure!(cycles > 0, "use a positive cycle count");
    let radio = Radio::default();
    let mut mic = armed(&radio).await?;
    let mut cold = Vec::with_capacity(cycles);
    let mut reused = Vec::with_capacity(cycles);
    resources("microphone ready at start")?;
    for pair in 1..=cycles {
        mic.keep_on(true);
        for timings in [&mut cold, &mut reused] {
            let begin = Instant::now();
            let mut reader = consumer(64000).await?;
            expect_phase(&mut mic, &radio, Phase::Starting).await?;
            mic.mute.caught_up();
            let feed = stream(mic.worker.as_ref().unwrap().input.clone(), 400);
            expect_phase(&mut mic, &radio, Phase::Active).await?;
            timings.push(begin.elapsed());
            capture(&mut reader).await?;
            reader.kill().await?;
            feed.abort();
            if let Err(error) = feed.await {
                assert!(error.is_cancelled(), "{error}");
            }
            expect_phase(&mut mic, &radio, Phase::Standby).await?;
        }
        mic.keep_on(false);
        expect_phase(&mut mic, &radio, Phase::Ready).await?;
        let sent = radio.sent.borrow();
        assert_eq!(sent.len(), 2 * pair);
        assert_eq!(sent[2 * pair - 2..], [START, STOP]);
        if pair % 50 == 0 {
            resources(&format!("microphone ready after {} readers", 2 * pair))?;
        }
    }
    latency("cold microphone activation", &mut cold);
    latency("standby stream reuse", &mut reused);
    mic.available(&radio, false).await?;
    assert!(mic.worker.is_none());
    resources("microphone stopped")
}
