use super::*;

#[tokio::test]
async fn returning_to_a_pair_does_not_inherit_pending_edits_or_old_frames() -> Result<()> {
    run(
        |prefs| {
            prefs.update(Some("00:11:22:33:44:66".into()), "popup", 0).unwrap();
        },
        async |desktop| {
            let other = Headset { connected: true, ..OFFLINE };
            desktop.bluez.object_server().at(OTHER, other).await?;
            let old_first = desktop.airpods().await?;
            old_first.report(&identity()).await?;
            desktop.shows("/status", json!("ready")).await?;
            desktop.shows("/pairs/1/connected", json!(true)).await?;
            let initial: Value = serde_json::from_str(&desktop.state.borrow().json)?;
            let first = initial["current"].as_str().unwrap();
            let second = initial["pairs"][1]["id"].as_str().unwrap();
            assert_ne!(first, second);

            let service = crate::ipc::serve(desktop.state.clone(), desktop.actions.clone(), false).await?;
            let client = Connection::session().await?;
            let proxy = zbus::Proxy::new(&client, "io.github.Lucenx9.PlasmaPods", "/PlasmaPods", "io.github.Lucenx9.PlasmaPods").await?;
            let set = async |pair: &str, key: &str, value: &str| {
                proxy.call::<_, _, String>("SetFor", &(pair, key, value)).await
            };
            set(first, "press", "2").await?;
            assert_eq!(old_first.written().await?, ("press", 2));
            desktop.shows("/device/pendingEdits/press/value", json!(2)).await?;

            set(first, "select", second).await?;
            let old_second = desktop.airpods().await?;
            old_second.report(&identity()).await?;
            desktop.shows("/status", json!("ready")).await?;
            desktop.shows("/current", json!(second)).await?;
            let stale = set(first, "press", "1").await.unwrap_err();
            assert!(matches!(&stale, zbus::Error::FDO(error)
                if matches!(error.as_ref(), zbus::fdo::Error::Failed(message) if message == "Device changed")), "{stale}");
            set(second, "press", "0").await?;
            assert_eq!(old_second.written().await?, ("press", 0));

            set(second, "select", first).await?;
            let new_first = desktop.airpods().await?;
            new_first.report(&identity()).await?;
            desktop.shows("/status", json!("ready")).await?;
            desktop.shows("/current", json!(first)).await?;
            desktop.shows("/device/pendingEdits", json!({})).await?;
            let returned: Value = serde_json::from_str(&desktop.state.borrow().json)?;
            assert!(returned["sessionRevision"].as_u64() > initial["sessionRevision"].as_u64());

            set(first, "press", "1").await?;
            assert_eq!(new_first.written().await?, ("press", 1));
            assert!(old_first.report(&reading("press", 2)).await.is_err());
            assert!(old_second.report(&reading("press", 0)).await.is_err());
            new_first.report(&reading("press", 1)).await?;
            desktop.shows("/device/settings/press", json!(1)).await?;
            desktop.shows("/device/pendingEdits", json!({})).await?;
            service.close().await?;
            Ok(())
        },
    ).await
}

#[tokio::test]
async fn replacing_bluez_replays_saved_off_and_zero_without_using_the_old_link() -> Result<()> {
    run(
        |_| {},
        async |desktop| {
            let old = desktop.airpods().await?;
            old.report(&identity()).await?;
            desktop.shows("/status", json!("ready")).await?;
            let first: Value = serde_json::from_str(&desktop.state.borrow().json)?;
            for key in ["conversation", "level"] {
                desktop.set(&format!("remember.{key}"), 0).await?;
                assert_eq!(old.written().await?, (key, 0));
                desktop
                    .shows(&format!("/device/pendingEdits/{key}/value"), json!(0))
                    .await?;
            }
            let saved = crate::preferences::Preferences::load().controls(Some(ADDRESS));
            assert_eq!(saved.get("conversation"), Some(&0));
            assert_eq!(saved.get("level"), Some(&0));

            desktop.replace_bluez().await?;
            let current = desktop.airpods().await?;
            desktop.shows("/current", first["current"].clone()).await?;
            desktop.shows("/device/pendingEdits", json!({})).await?;
            desktop.shows("/device/settings", json!({})).await?;
            assert!(old.report(&reading("conversation", 1)).await.is_err());
            current.report(&identity()).await?;
            for key in ["conversation", "level"] {
                assert_eq!(current.written().await?, (key, 0));
                current.report(&reading(key, 0)).await?;
                desktop
                    .shows(&format!("/device/settings/{key}"), json!(0))
                    .await?;
            }
            desktop.shows("/device/pendingEdits", json!({})).await?;
            Ok(())
        },
    )
    .await
}
