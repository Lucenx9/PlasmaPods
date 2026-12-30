use super::*;

fn paused_requests(app: &mut App<'_>) -> mpsc::Sender<Request> {
    let (tx, rx) = mpsc::channel(1);
    app.rx = rx;
    tokio::time::pause();
    tx
}

#[tokio::test]
async fn failed_open_serves_requests_without_restarting_the_disconnect_grace() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let tx = paused_requests(&mut app);
    let start = Instant::now();
    let opening = app.open_link(
        async { anyhow::bail!("socket closed") },
        std::future::pending(),
    );
    tokio::pin!(opening);
    assert!(futures_util::poll!(&mut opening).is_pending());

    tokio::time::advance(Duration::from_millis(500)).await;
    let (req, mut reply) = request("language", 2);
    tx.try_send(req).unwrap();
    assert!(futures_util::poll!(&mut opening).is_pending());
    reply.try_recv().expect("request blocked during grace")?;

    let error = opening.await.err().context("lost socket error")?;
    assert_eq!(error.to_string(), "socket closed");
    assert!((Duration::from_secs(1)..Duration::from_millis(1010)).contains(&start.elapsed()));
    Ok(())
}

#[tokio::test]
async fn disconnect_at_the_grace_deadline_wins_over_a_stale_retry() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let model = Model::lookup("A3048").unwrap();
    let first = ready_pair(&mut app, model);
    app.reset("sync");
    let tx = paused_requests(&mut app);
    let (disconnect, dropped) = oneshot::channel();
    let mut opening = Box::pin(
        app.open_link(async { anyhow::bail!("socket closed") }, async {
            dropped.await.unwrap();
        }),
    );
    assert!(futures_util::poll!(&mut opening).is_pending());

    // All three are ready on the next poll. The disconnect must win.
    tokio::time::sleep(Duration::from_millis(1001)).await;
    disconnect.send(()).unwrap();
    let (mut retry, reply) = request("refresh", 1);
    retry.target = Some(first.id);
    tx.try_send(retry).unwrap();
    assert!(opening.await?.is_none());

    app.use_pairs(Some(vec![Pair::simulated(1, model)]));
    let stale = app.rx.try_recv().context("retry consumed before switch")?;
    assert!(!app.idle(stale).await?);
    assert_eq!(reply.await?.unwrap_err().to_string(), "Device changed");
    Ok(())
}

#[tokio::test]
async fn slow_disconnect_during_grace_preserves_both_errors_and_the_queue() -> Result<()> {
    let Some((bus, session)) = connection::isolated_bluez().await? else {
        return Ok(());
    };
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.state.pairs[0].device = Some(session.adapter("hci0")?.device(bluer::Address([1; 6]))?);
    app.reset("sync");
    let tx = paused_requests(&mut app);
    let mut opening = Box::pin(app.open_link(
        async { anyhow::bail!("socket closed") },
        std::future::pending(),
    ));
    assert!(futures_util::poll!(&mut opening).is_pending());

    // The private BlueZ device never answers Disconnect.
    let (mut disconnect, mut reply) = request("disconnect", 1);
    disconnect.target = Some(pair.id);
    tx.try_send(disconnect).unwrap();
    assert!(futures_util::poll!(&mut opening).is_pending());
    let (next, applied) = request("language", 2);
    tx.try_send(next).unwrap();
    tokio::time::advance(Duration::from_secs(2)).await;
    assert!(futures_util::poll!(&mut opening).is_pending());
    let error = opening.await.err().context("lost socket error")?;
    assert_eq!(error.to_string(), "socket closed");
    assert_eq!(
        reply.try_recv()?.unwrap_err().to_string(),
        "Disconnection timed out"
    );

    app.reset("unavailable");
    let queued = app
        .rx
        .try_recv()
        .context("preference consumed before retry")?;
    app.idle(queued).await?;
    assert_eq!(applied.await??, app.state.revision);
    assert_eq!(app.state.language, 2);
    Ok(())
}

#[tokio::test]
async fn retry_during_grace_keeps_its_slot_and_clears_the_next_backoff() -> Result<()> {
    let (_daemon, bus) = private_bus().await;
    let mut app = app(&bus);
    let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
    app.reset("sync");
    let tx = paused_requests(&mut app);
    let mut opening = Box::pin(app.open_link(
        async { anyhow::bail!("socket closed") },
        std::future::pending(),
    ));
    assert!(futures_util::poll!(&mut opening).is_pending());

    tokio::time::advance(Duration::from_millis(500)).await;
    let slots = std::sync::Arc::new(tokio::sync::Semaphore::new(1));
    let (mut req, mut reply) = request("refresh", 1);
    req.target = Some(pair.id);
    req.queue_slot = Some(slots.clone().try_acquire_owned()?);
    tx.try_send(req).unwrap();
    assert!(futures_util::poll!(&mut opening).is_pending());
    let (pref, mut applied) = request("language", 2);
    tx.try_send(pref).unwrap();
    assert!(futures_util::poll!(&mut opening).is_pending());
    assert_eq!(slots.available_permits(), 0);
    assert!(reply.try_recv().is_err());
    assert!(applied.try_recv().is_err());

    let error = opening.await.err().context("lost socket error")?;
    assert_eq!(error.to_string(), "socket closed");
    app.reset("unavailable");
    let mut retry = connection::LinkRetry::default();
    retry.failed(false);
    let start = Instant::now();
    app.wait_for_change(std::future::pending(), &mut retry)
        .await?;
    assert!(
        start.elapsed() < Duration::from_millis(10),
        "refresh did not clear the retry delay"
    );
    assert!(!retry.waiting());
    reply.try_recv()??;
    assert_eq!(slots.available_permits(), 1);
    assert!(applied.try_recv().is_err());
    let next = app.rx.try_recv()?;
    app.idle(next).await?;
    assert_eq!(applied.try_recv()??, app.state.revision);
    assert_eq!(app.state.language, 2);
    Ok(())
}
