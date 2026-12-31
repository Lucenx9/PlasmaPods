use super::*;
use crate::measure::{latency, resources};

const REPORTS_PER_CYCLE: usize = 10;
const RESTART_EVERY: usize = 50;

async fn ready(desktop: &mut Desktop) -> Result<AirPods> {
    let airpods = desktop.airpods().await?;
    airpods.report(&identity()).await?;
    desktop.shows("/status", json!("ready")).await?;
    Ok(airpods)
}

async fn battery(airpods: &AirPods, desktop: &mut Desktop, level: u8) -> Result<()> {
    airpods
        .report(&[4, 0, 4, 0, 4, 0, 1, 4, 1, level, 2, 0])
        .await?;
    desktop.shows("/device/levels/0", json!(level)).await
}

async fn disconnect(airpods: AirPods, desktop: &mut Desktop) -> Result<()> {
    desktop.bluetooth(false).await?;
    desktop.shows("/status", json!("offline")).await?;
    desktop
        .shows("/device/levels", json!([null, null, null]))
        .await?;
    assert!(
        airpods.0.try_send(&reading("mode", 2)).is_err(),
        "AACP socket survived disconnect"
    );
    assert_eq!(desktop.actions.capacity(), desktop.actions.max_capacity());
    Ok(())
}

async fn soak(airpods: &AirPods, desktop: &mut Desktop, duration: Duration) -> Result<()> {
    let start = Instant::now();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut reports = 0;
    while start.elapsed() < duration {
        tick.tick().await;
        battery(airpods, desktop, reports % 101).await?;
        reports = (reports + 1) % 101;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "opt-in live-session stress and release benchmark"]
async fn repeated_lifecycle_and_battery_reports() -> Result<()> {
    let cycles: usize = std::env::var("PLASMAPODS_LINK_CYCLES").map_or(Ok(1_000), |n| n.parse())?;
    anyhow::ensure!(cycles > 0, "use a positive cycle count");
    let soak_seconds =
        std::env::var("PLASMAPODS_SOAK_SECONDS").map_or(Ok(60), |value| value.parse())?;
    run(
        |_| {},
        async |desktop| {
            let first = ready(desktop).await?;
            disconnect(first, desktop).await?;
            resources("offline warmup")?;
            let mut reports = Vec::new();
            let mut reconnects = Vec::new();
            let mut restarts = Vec::new();
            for cycle in 1..=cycles {
                let begin = Instant::now();
                desktop.bluetooth(true).await?;
                let airpods = ready(desktop).await?;
                reconnects.push(begin.elapsed());

                for level in 0..REPORTS_PER_CYCLE as u8 {
                    let sent = Instant::now();
                    battery(&airpods, desktop, level).await?;
                    reports.push(sent.elapsed());
                }
                for mode in [2, 4, 3, 2] {
                    desktop.set("mode", mode).await?;
                    assert_eq!(airpods.written().await?, ("mode", mode));
                    airpods.report(&reading("mode", mode)).await?;
                    desktop.shows("/device/settings/mode", json!(mode)).await?;
                }
                disconnect(airpods, desktop).await?;

                if cycle % RESTART_EVERY == 0 || cycle == cycles {
                    let begin = Instant::now();
                    desktop.replace_bluez().await?;
                    let airpods = ready(desktop).await?;
                    restarts.push(begin.elapsed());
                    disconnect(airpods, desktop).await?;
                    resources(&format!("offline after {cycle} reconnects"))?;
                }
            }
            latency("synthetic battery to published state", &mut reports);
            latency("synthetic Bluetooth reconnect to ready", &mut reconnects);
            latency("BlueZ owner replacement to ready", &mut restarts);

            desktop.bluetooth(true).await?;
            let airpods = ready(desktop).await?;
            resources("soak ready start")?;
            soak(&airpods, desktop, Duration::from_secs(soak_seconds)).await?;
            resources("soak ready end")?;
            disconnect(airpods, desktop).await?;
            resources("offline after soak")
        },
    )
    .await
}
