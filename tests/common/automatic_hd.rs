use super::*;

#[tokio::test]
async fn new_pair_offers_hd_on_wear_and_respects_off_on_reconnect() -> Result<()> {
    let fresh = |prefs: &mut Preferences| *prefs = Preferences::load();
    run(fresh, async |desktop| {
        let airpods = desktop.airpods().await?;
        airpods.report(&[4, 0, 4, 0, 6, 0, 1, 1]).await?;
        desktop.shows("/status", json!("ready")).await?;
        desktop.shows("/rememberedHD", Value::Null).await?;
        airpods.report(&identity()).await?;
        desktop.shows("/hdMic", json!("off")).await?;
        let state: Value = serde_json::from_str(&desktop.state.borrow().json)?;
        assert_eq!(state["rememberedHD"], "plain");
        assert_eq!(state["hdMicDefault"], true);
        assert_eq!(state["hdMicKeepOn"], true);
        assert_eq!(state["hdMicDictation"], false);

        // The private bus lacks logind. Reaching the worker fails before PipeWire.
        airpods.report(&[4, 0, 4, 0, 6, 0, 0, 0]).await?;
        desktop.shows("/hdMic", json!("failed")).await?;
        // No app could open this input. No microphone command should reach the pair.
        while let Ok(frame) = timeout(Duration::from_millis(50), airpods.frame()).await {
            assert_ne!(frame?.get(4), Some(&0x58));
        }
        desktop.set("hdMic", 0).await?;
        let mut stopped = Preferences::load();
        stopped.ensure_loaded()?;
        assert!(!stopped.initialize_hd(ADDRESS.into()));
        let stopped = stopped.get(Some(ADDRESS));
        assert!(stopped.remembered_hd.is_none());
        assert!(stopped.hd_default);
        assert_eq!(stopped.hd_keep_on, Some(true));

        desktop.set("hdMicDefault", 0).await?;
        desktop.set("hdMicKeepOn", 0).await?;
        let mut reloaded = Preferences::load();
        reloaded.ensure_loaded()?;
        assert!(!reloaded.initialize_hd(ADDRESS.into()));
        let saved = reloaded.get(Some(ADDRESS));
        assert!(saved.remembered_hd.is_none());
        assert!(!saved.hd_default);
        assert_eq!(saved.hd_keep_on, Some(false));

        desktop.bluetooth(false).await?;
        desktop.shows("/status", json!("offline")).await?;
        desktop.bluetooth(true).await?;
        let next = desktop.airpods().await?;
        next.report(&[4, 0, 4, 0, 6, 0, 0, 0]).await?;
        next.report(&identity()).await?;
        desktop.shows("/hdMic", json!("off")).await?;
        let state: Value = serde_json::from_str(&desktop.state.borrow().json)?;
        assert!(state["rememberedHD"].is_null());
        assert_eq!(state["hdMicDefault"], false);
        assert_eq!(state["hdMicKeepOn"], false);
        Ok(())
    })
    .await
}
