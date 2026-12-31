use super::*;
use futures_util::poll;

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

#[tokio::test(start_paused = true)]
async fn overlapping_commands_keep_their_targets_and_publication_revisions() {
    let (publish, state) = watch::channel(Published {
        json: r#"{"revision":1}"#.into(),
        current: Some("first".into()),
        ..Default::default()
    });
    let (actions, mut requests) = mpsc::channel(2);
    let interface = Interface {
        slots: Arc::new(Semaphore::new(actions.max_capacity())),
        state,
        actions,
        shortcut: Default::default(),
    };
    let mut wait = std::pin::pin!(interface.wait(r#"{"revision":1}"#));
    assert!(poll!(&mut wait).is_pending());

    let mut shortcut = std::pin::pin!(interface.set("mode", "2"));
    assert!(poll!(&mut shortcut).is_pending());
    let first = requests.try_recv().unwrap();
    publish.send_modify(|state| {
        state.json = r#"{"revision":2}"#.into();
        state.current = Some("second".into());
    });

    let mut widget = std::pin::pin!(interface.set_for("first", "level", "0"));
    assert!(poll!(&mut widget).is_pending());
    let second = requests.try_recv().unwrap();
    assert_eq!(
        (first.target.as_deref(), first.key.as_str(), first.value),
        (Some("first"), "mode", 2)
    );
    assert_eq!(
        (second.target.as_deref(), second.key.as_str(), second.value),
        (Some("first"), "level", 0)
    );

    // Let Wait skip revision 2 and expose revision 3 before either caller processes its reply.
    publish.send_modify(|state| state.json = r#"{"revision":3}"#.into());
    second.reply.send(Ok(3)).unwrap();
    assert_eq!(wait.await, r#"{"revision":3}"#);
    assert_eq!(widget.await.unwrap(), "3");
    assert!(poll!(&mut shortcut).is_pending());
    first.reply.send(Ok(2)).unwrap();
    assert_eq!(shortcut.await.unwrap(), "2");
}

#[tokio::test(start_paused = true)]
async fn timed_out_command_keeps_its_slot_until_the_session_retires_it() {
    let (_publish, state) = watch::channel(Published::default());
    let (actions, mut requests) = mpsc::channel(1);
    let interface = Interface {
        slots: Arc::new(Semaphore::new(actions.max_capacity())),
        state,
        actions,
        shortcut: Default::default(),
    };
    let mut command = std::pin::pin!(interface.set_for("first", "level", "0"));
    assert!(poll!(&mut command).is_pending());
    let in_flight = requests.try_recv().unwrap();
    assert!(matches!(command.await, Err(fdo::Error::TimedOut(_))));
    assert!(in_flight.reply.is_closed());
    assert!(matches!(
        interface.set_for("first", "level", "1").await,
        Err(fdo::Error::Failed(message)) if message == "Service busy"
    ));

    drop(in_flight);
    let mut next = std::pin::pin!(interface.set_for("first", "level", "1"));
    assert!(poll!(&mut next).is_pending());
    drop(requests.try_recv().unwrap());
    assert!(matches!(
        next.await,
        Err(fdo::Error::Failed(message)) if message == "Session ended"
    ));
    assert_eq!(interface.slots.available_permits(), 1);
}
