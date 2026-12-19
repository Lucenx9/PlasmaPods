use anyhow::{Context, Result};
use plasmapods::audio::Conversation;
use std::fs;
use tokio::time::{Duration, sleep, timeout};

#[allow(dead_code)]
#[path = "common/pulse.rs"]
mod pulse;
use pulse::wait_for;

#[test]
fn repeated_mixer_failure_before_output_loss_restores_on_return() -> Result<()> {
    pulse::isolated(repeated_mixer_failure)
}

#[tokio::main(flavor = "current_thread")]
async fn repeated_mixer_failure() -> Result<()> {
    let pair = "00:11:22:33:44:55".parse()?;
    fs::write("volume", "40000\n")?;
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    wait_for("16384").await?;
    fs::write("fail-twice", "")?;
    fs::write("vanish-on-second-failure", "")?;
    worker.limit(100, false).await;
    timeout(Duration::from_secs(3), async {
        while fs::metadata("gone").is_err() {
            sleep(Duration::from_millis(15)).await;
        }
    })
    .await?;
    sleep(Duration::from_millis(100)).await;
    fs::write("index", "43\n")?;
    fs::remove_file("gone")?;
    wait_for("40000")
        .await
        .context("repeated mixer failure left the volume lowered")?;
    worker.shutdown().await;
    for marker in [
        "fail-twice",
        "vanish-on-second-failure",
        "write-failures",
        "index",
    ] {
        let _ = fs::remove_file(marker);
    }
    Ok(())
}
