use super::{super::super::lifecycle, *};
use tokio::sync::mpsc::Receiver;

fn auto_pause(prefs: &mut crate::preferences::Preferences) {
    prefs.update(Some(ADDRESS.into()), "pause", 1).unwrap();
}

fn worn(second: u8) -> [u8; 8] {
    [4, 0, 4, 0, 6, 0, 0, second]
}

async fn pause_on_removal(desktop: &mut Desktop) -> Result<(AirPods, Receiver<&'static str>)> {
    let mut calls = lifecycle::mpris::serve(&desktop.bluez, true, || {}).await?;
    pulse::music_stream(false)?;
    let airpods = desktop.airpods().await?;
    airpods.report(&worn(0)).await?;
    airpods.report(&worn(1)).await?;
    assert_eq!(timeout(LIMIT, calls.recv()).await?, Some("Pause"));
    pulse::music_stream(true)?;
    desktop.shows("/device/worn", json!(1)).await?;
    Ok((airpods, calls))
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
