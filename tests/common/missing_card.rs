use super::*;
use std::sync::OnceLock;
use tokio::sync::mpsc;

// Each session loop test has its own process and private system bus.
static REQUESTS: OnceLock<mpsc::UnboundedSender<&'static str>> = OnceLock::new();

pub(super) fn requested(alias: &'static str) -> zbus::fdo::Result<()> {
    REQUESTS
        .get()
        .expect("unexpected profile request")
        .send(alias)
        .unwrap();
    if std::path::Path::new("refuse-profiles").exists() {
        return Err(zbus::fdo::Error::Failed("no profile".into()));
    }
    Ok(())
}

fn requests() -> mpsc::UnboundedReceiver<&'static str> {
    let (tx, rx) = mpsc::unbounded_channel();
    REQUESTS.set(tx).unwrap();
    rx
}

const WORN: [u8; 8] = [4, 0, 4, 0, 6, 0, 0, 1];
const REMOVED: [u8; 8] = [4, 0, 4, 0, 6, 0, 1, 1];

#[tokio::test]
async fn a_failed_card_read_retries_without_an_audio_event() -> Result<()> {
    run(
        |_| {
            fs::write("gone", "").unwrap();
            fs::write("cards", "invalid\n").unwrap();
        },
        async |desktop| {
            let mut requests = requests();
            desktop.airpods().await?.report(&WORN).await?;
            wait_for_file("observed-cards").await?;
            fs::remove_file("cards")?;
            let start = Instant::now();
            assert_eq!(timeout(LIMIT, requests.recv()).await?, Some("Mine"));
            assert!(start.elapsed() >= Duration::from_secs(8));
            Ok(())
        },
    )
    .await
}

#[tokio::test]
async fn a_card_with_its_profile_off_resets_the_grace_period() -> Result<()> {
    run(
        |_| fs::write("gone", "").unwrap(),
        async |desktop| {
            let mut requests = requests();
            let airpods = desktop.airpods().await?;
            airpods.report(&WORN).await?;
            wait_for_file("observed-cards").await?;
            fs::remove_file("observed-cards")?;
            fs::write("cards", "[{\"name\":\"bluez_card.00_11_22_33_44_55\",\"properties\":{},\"active_profile\":\"off\"}]\n")?;
            // The first reply can still be in flight. The next query means recovery
            // has seen the card and discarded the old grace period.
            wait_for_file("rechecked-cards").await?;
            airpods.report(&REMOVED).await?;
            desktop.shows("/device/worn", json!(0)).await?;
            let start = Instant::now();
            fs::remove_file("cards")?;
            fs::write("event", "")?;
            airpods.report(&WORN).await?;
            assert_eq!(timeout(LIMIT, requests.recv()).await?, Some("Mine"));
            assert!(start.elapsed() >= Duration::from_secs(8));
            Ok(())
        },
    )
    .await
}

#[tokio::test]
async fn missing_card_recovery_waits_for_wear_and_only_rearms_after_bluetooth_reconnect()
-> Result<()> {
    run(
        |_| {
            fs::write("gone", "").unwrap();
            fs::write("refuse-profiles", "").unwrap();
        },
        async |desktop| {
            let mut requests = requests();
            let airpods = desktop.airpods().await?;
            airpods.report(&identity()).await?;
            desktop.shows("/status", json!("ready")).await?;
            assert!(
                timeout(Duration::from_secs(10), requests.recv())
                    .await
                    .is_err()
            );
            airpods.report(&WORN).await?;
            assert_eq!(
                timeout(Duration::from_secs(4), requests.recv()).await?,
                Some("Mine")
            );
            // BlueZ refused. Reopening just AACP must not repeat the request.
            airpods.report(&[]).await?;
            desktop.shows("/status", json!("unavailable")).await?;
            let airpods = desktop.airpods().await?;
            airpods.report(&WORN).await?;
            desktop.shows("/device/worn", json!(1)).await?;
            assert!(
                timeout(Duration::from_secs(10), requests.recv())
                    .await
                    .is_err()
            );
            desktop.set("disconnect", 1).await?;
            desktop.shows("/status", json!("offline")).await?;
            fs::remove_file("refuse-profiles")?;
            desktop.bluetooth(true).await?;
            desktop.airpods().await?.report(&WORN).await?;
            assert_eq!(timeout(LIMIT, requests.recv()).await?, Some("Mine"));
            Ok(())
        },
    )
    .await
}

#[tokio::test]
async fn removing_both_airpods_cancels_the_final_card_check() -> Result<()> {
    run(
        |_| fs::write("gone", "").unwrap(),
        async |desktop| {
            let mut requests = requests();
            let airpods = desktop.airpods().await?;
            airpods.report(&WORN).await?;
            desktop.shows("/device/worn", json!(1)).await?;
            wait_for_file("observed-cards").await?;
            fs::write("hold-cards", "")?;
            wait_for_file("held-cards").await?;
            airpods.report(&REMOVED).await?;
            desktop.shows("/device/worn", json!(0)).await?;
            fs::remove_file("hold-cards")?;
            assert!(
                timeout(Duration::from_millis(500), requests.recv())
                    .await
                    .is_err()
            );
            airpods.report(&WORN).await?;
            assert_eq!(
                timeout(Duration::from_secs(4), requests.recv()).await?,
                Some("Mine")
            );
            Ok(())
        },
    )
    .await
}

async fn wait_for_file(path: &str) -> Result<()> {
    timeout(LIMIT, async {
        while !fs::exists(path)? {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        anyhow::Ok(())
    })
    .await
    .with_context(|| format!("waiting for {path}"))?
}

#[tokio::test]
async fn worn_airpods_recover_a_missing_card_without_a_bluetooth_disconnect() -> Result<()> {
    run(
        |_| fs::write("gone", "").unwrap(),
        async |desktop| {
            let mut requests = requests();
            let start = Instant::now();
            let airpods = desktop.airpods().await?;
            airpods.report(&WORN).await?;
            desktop.shows("/device/worn", json!(1)).await?;
            assert_eq!(
                timeout(Duration::from_secs(12), requests.recv()).await,
                Ok(Some("Mine")),
                "expected BlueZ Connect for the already connected pair"
            );
            assert!(start.elapsed() >= Duration::from_secs(8));
            desktop.shows("/volume", Value::Null).await?;
            fs::remove_file("gone")?;
            fs::write("event", "")?;
            desktop.shows("/volume", json!(50)).await?;
            desktop.shows("/device/worn", json!(1)).await?;
            Ok(())
        },
    )
    .await
}

#[tokio::test]
async fn an_unreadable_card_list_does_not_hide_a_returning_output() -> Result<()> {
    run(
        |_| {
            fs::write("gone", "").unwrap();
            fs::write("cards", "invalid\n").unwrap();
        },
        async |desktop| {
            let airpods = desktop.airpods().await?;
            airpods.report(&WORN).await?;
            desktop.shows("/device/worn", json!(1)).await?;
            timeout(Duration::from_secs(3), async {
                wait_for_file("observed-cards").await?;
                fs::remove_file("gone")?;
                fs::write("event", "")?;
                desktop.shows("/volume", json!(50)).await
            })
            .await
            .context("the card query stopped the output subscription")??;
            Ok(())
        },
    )
    .await
}
