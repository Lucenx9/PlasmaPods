use super::*;

#[tokio::test(start_paused = true)]
async fn wait_blocks_on_the_current_snapshot_until_a_change() {
    let (publish, state) = watch::channel(Published {
        json: "first".into(),
        ..Default::default()
    });
    let interface = Interface {
        slots: Arc::new(Semaphore::new(1)),
        state,
        actions: mpsc::channel(1).0,
        shortcut: Default::default(),
    };
    let current = interface.wait("").await;
    assert_eq!(current, "first");
    let mut next = tokio::spawn(async move { interface.wait(&current).await });
    let second = Duration::from_secs(1);
    assert!(timeout(second, &mut next).await.is_err());
    publish.send_modify(|state| state.json = "second".into());
    assert_eq!(timeout(second, next).await.unwrap().unwrap(), "second");
}
