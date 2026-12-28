use super::{super::super::lifecycle, *};
use tokio::sync::mpsc::Receiver;

fn auto_pause(prefs: &mut crate::preferences::Preferences) {
    prefs.update(Some(ADDRESS.into()), "pause", 1).unwrap();
}

const START: [u8; 10] = [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 1];
const END: [u8; 10] = [4, 0, 4, 0, 0x4b, 0, 2, 0, 1, 6];

fn worn(second: u8) -> [u8; 8] {
    [4, 0, 4, 0, 6, 0, 0, second]
}

async fn pause_on_removal(desktop: &mut Desktop) -> Result<(AirPods, Receiver<&'static str>)> {
    let mut calls = lifecycle::mpris::serve(&desktop.bluez, true, || {}).await?;
    pulse::music_stream(false)?;
    let airpods = desktop.airpods().await?;
    airpods.report(&worn(0)).await?;
    airpods.report(&worn(1)).await?;
    desktop.shows("/device/worn", json!(1)).await?;
    assert_eq!(calls.try_recv().ok(), Some("Pause"));
    pulse::music_stream(true)?;
    Ok((airpods, calls))
}

struct Frozen;
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Frozen {
    #[zbus(property)]
    async fn desktop_entry(&self) -> String {
        std::future::pending().await
    }
}

#[tokio::test]
async fn unrelated_frozen_players_do_not_block_auto_pause() -> Result<()> {
    run(auto_pause, async |desktop| {
        let players = [Connection::system().await?, Connection::system().await?];
        for (index, player) in players.iter().enumerate() {
            player
                .object_server()
                .at("/org/mpris/MediaPlayer2", Frozen)
                .await?;
            player
                .request_name(format!("org.mpris.MediaPlayer2.Frozen{index}"))
                .await?;
        }
        let (airpods, mut calls) = pause_on_removal(desktop).await?;
        airpods.report(&worn(0)).await?;
        assert_eq!(timeout(LIMIT, calls.recv()).await?, Some("Play"));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn an_aacp_retry_keeps_the_automatic_resume() -> Result<()> {
    run(auto_pause, async |desktop| {
        let (airpods, mut calls) = pause_on_removal(desktop).await?;
        // Only the control channel closes. The Bluetooth connection stays open.
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&worn(0)).await?;
        desktop.shows("/device/worn", json!(2)).await?;
        assert_eq!(timeout(LIMIT, calls.recv()).await?, Some("Play"));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_failed_bluez_read_keeps_the_automatic_resume() -> Result<()> {
    run(auto_pause, async |desktop| {
        let (airpods, mut calls) = pause_on_removal(desktop).await?;
        let server = desktop.bluez.object_server();
        let adapter = server.interface::<_, Adapter>("/org/bluez/hci0").await?;
        adapter.get_mut().await.responds = false;
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("radio")).await?;
        adapter.get_mut().await.responds = true;
        // Retry skips the wait before the next read.
        desktop.set("refresh", 1).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&worn(0)).await?;
        assert_eq!(timeout(LIMIT, calls.recv()).await?, Some("Play"));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn choosing_another_pair_ends_the_automatic_resume() -> Result<()> {
    run(auto_pause, async |desktop| {
        let other = Headset {
            alias: "Other",
            connected: true,
        };
        desktop.bluez.object_server().at(OTHER, other).await?;
        let (_airpods, mut calls) = pause_on_removal(desktop).await?;
        desktop.shows("/pairs/1/connected", json!(true)).await?;
        let state: Value = serde_json::from_str(&desktop.state.borrow().json)?;
        let mut airpods = None;
        for index in [1, 0] {
            let (mut req, reply) = request("select", 0);
            req.target.clone_from(&desktop.state.borrow().current);
            req.text = state["pairs"][index]["id"].as_str().map(str::to_owned);
            assert!(desktop.actions.try_send(req).is_ok());
            timeout(LIMIT, reply).await???;
            airpods = Some(desktop.airpods().await?);
        }
        airpods.unwrap().report(&worn(0)).await?;
        desktop.shows("/device/worn", json!(2)).await?;
        // The service does not wait for the player to answer Play.
        let resumed = timeout(Duration::from_millis(300), calls.recv()).await;
        assert!(resumed.is_err());
        Ok(())
    })
    .await
}

/// Speech pauses the player, then the control channel closes and opens again.
/// The new channel can start with a speech report.
async fn speech_across_an_aacp_retry(first: Option<[u8; 10]>) -> Result<()> {
    let speech_pause = |prefs: &mut crate::preferences::Preferences| {
        for (key, value) in [("duckMode", 2), ("duckResume", 1)] {
            prefs.update(Some(ADDRESS.into()), key, value).unwrap();
        }
    };
    run(speech_pause, async |desktop| {
        let mut calls = lifecycle::mpris::serve(&desktop.bluez, true, || {}).await?;
        pulse::music_stream(false)?;
        let airpods = desktop.airpods().await?;
        for frame in [&identity()[..], &worn(0), &START] {
            airpods.report(frame).await?;
        }
        assert_eq!(timeout(LIMIT, calls.recv()).await?, Some("Pause"));
        pulse::music_stream(true)?;
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        let airpods = desktop.airpods().await?;
        // Only the next channel can tell that the AirPods are still worn.
        assert!(calls.try_recv().is_err());
        if let Some(speech) = first {
            airpods.report(&speech).await?;
        }
        airpods.report(&identity()).await?;
        airpods.report(&worn(0)).await?;
        if first == Some(START) {
            desktop.shows("/device/worn", json!(2)).await?;
            let early = timeout(Duration::from_millis(300), calls.recv()).await;
            assert!(early.is_err(), "resumed during the conversation");
            airpods.report(&END).await?;
        }
        assert_eq!(timeout(LIMIT, calls.recv()).await?, Some("Play"));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn an_aacp_retry_resumes_playback_paused_by_speech() -> Result<()> {
    speech_across_an_aacp_retry(None).await
}

#[tokio::test]
async fn speech_that_goes_on_after_an_aacp_retry_resumes_at_its_end() -> Result<()> {
    speech_across_an_aacp_retry(Some(START)).await
}

#[tokio::test]
async fn speech_that_ends_right_after_an_aacp_retry_resumes_playback() -> Result<()> {
    speech_across_an_aacp_retry(Some(END)).await
}
