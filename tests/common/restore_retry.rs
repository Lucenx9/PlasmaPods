use super::*;

#[tokio::test]
async fn sync_retry_preserves_restore_until_a_model_arrives() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs.remember_control(ADDRESS.into(), "mode", 2);
    };
    run(saved, async |desktop| {
        let first = desktop.airpods().await?;
        desktop.shows("/status", json!("sync")).await?;
        first.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;

        let retry = desktop.airpods().await?;
        retry.report(&reading("mode", 3)).await?;
        desktop.shows("/device/settings/mode", json!(3)).await?;
        desktop.shows("/device/model", Value::Null).await?;
        retry.report(&identity()).await?;
        assert_eq!(retry.written().await?, ("mode", 2));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn an_aacp_retry_leaves_later_changes_alone() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        prefs.remember_control(ADDRESS.into(), "level", 0);
    };
    run(saved, async |desktop| {
        let airpods = desktop.airpods().await?;
        airpods.report(&identity()).await?;
        assert_eq!(airpods.written().await?, ("level", 0));
        // Only the control channel closes. The session reads that as an empty packet.
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        // The session opens another channel by itself.
        let airpods = desktop.airpods().await?;
        airpods.report(&reading("level", 80)).await?;
        airpods.report(&identity()).await?;
        // The level alone makes the session ready. Controls also need the model.
        desktop
            .shows("/device/model/number", json!("A3063"))
            .await?;
        desktop.shows("/device/settings/level", json!(80)).await?;
        desktop.set("remember.press", 1).await?;
        assert_eq!(airpods.written().await?, ("press", 1));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_failed_restore_keeps_its_warning_until_the_choice_is_sent() -> Result<()> {
    let saved = |prefs: &mut crate::preferences::Preferences| {
        for (key, value) in [("allowOff", 1), ("cycle", 7)] {
            prefs.remember_control(ADDRESS.into(), key, value);
        }
    };
    run(saved, async |desktop| {
        let failed = json!("Could not send command");
        let airpods = desktop.airpods().await?;
        airpods.report(&reading("allowOff", 1)).await?;
        airpods.refuse_writes()?;
        airpods.report(&identity()).await?;
        desktop.shows("/error", failed.clone()).await?;

        // Without Off the cycle cannot be sent, but it is still waiting.
        airpods.report(&reading("allowOff", 0)).await?;
        desktop.shows("/device/settings/allowOff", json!(0)).await?;
        desktop.shows("/error", failed.clone()).await?;

        // Only the control channel closes, so the choice waits for the next one.
        airpods.report(&[]).await?;
        desktop.shows("/status", json!("unavailable")).await?;
        desktop.shows("/error", failed.clone()).await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&reading("allowOff", 0)).await?;
        airpods.report(&identity()).await?;
        desktop
            .shows("/device/model/number", json!("A3063"))
            .await?;
        desktop.shows("/error", failed).await?;
        airpods.report(&reading("allowOff", 1)).await?;
        assert_eq!(airpods.written().await?, ("cycle", 7));
        desktop.shows("/error", json!("")).await?;
        Ok(())
    })
    .await
}
