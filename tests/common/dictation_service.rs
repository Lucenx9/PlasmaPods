use super::*;
use tokio::time::{Duration, timeout};

// Each isolated BlueZ fixture runs in its own process.
type Peer = (bluer::Address, Channel);
static PEERS: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<Peer>> =
    std::sync::OnceLock::new();

pub(crate) fn peers() -> tokio::sync::mpsc::UnboundedReceiver<Peer> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    PEERS.set(tx).unwrap();
    rx
}

pub(super) fn channel(pair: bluer::Address) -> Result<Channel> {
    let (client, peer) = Channel::pair()?;
    PEERS
        .get()
        .ok_or_else(|| anyhow::anyhow!("No simulated channel"))?
        .send((pair, peer))?;
    Ok(client)
}

// Synthetic table with a different value range from the one reported by Pods.
const UUIDS: [u128; 6] = [
    0xf195b8fba9e24401858b2f87a06928a8,
    0xe1f9b8357e47413daf94c68e574b8f7e,
    0xa08ce5ef698a42a2b9807f3ac00b3845,
    0x6288ea2d7b8947ad890b9fa6bf3cfc58,
    0x3f1c161d6473474691f56d27610780c6,
    0xc7c6947d31654bcb8eafb328896cb531,
];

async fn expect(peer: &Channel, bytes: &[u8]) {
    let mut packet = [0; 128];
    let len = timeout(Duration::from_secs(2), peer.recv(&mut packet))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&packet[..len], bytes);
}

async fn declarations(peer: &Channel) {
    expect(peer, &[8, 1, 0, 255, 255, 3, 40]).await;
    peer.send(&[0x1d, 1, 0, 0]).await.unwrap();
    expect(peer, &[0x1e]).await;
    peer.send(&[0x0a, 1, 0]).await.unwrap();
    expect(peer, &[1, 10, 0, 0, 6]).await;
    let mut declarations = vec![9, 21];
    for (i, id) in UUIDS.iter().enumerate() {
        let handle = 20 + 3 * i as u8;
        declarations.extend([handle, 1, 0x16, handle + 1, 1]);
        declarations.extend(id.to_le_bytes());
    }
    peer.send(&declarations).await.unwrap();
    expect(peer, &[8, 36, 1, 255, 255, 3, 40]).await;
}

async fn until_codec_read(peer: &Channel, error_handle: u16) {
    declarations(peer).await;
    let [lo, hi] = error_handle.to_le_bytes();
    peer.send(&[1, 8, lo, hi, 10]).await.unwrap();
    for (handle, end) in [(28, 28), (31, 31), (34, 34), (37, 255)] {
        expect(peer, &[4, handle, 1, end, if end == 255 { 255 } else { 1 }]).await;
        peer.send(&[5, 1, handle, 1, 2, 41]).await.unwrap();
    }
    expect(peer, &[10, 21, 1]).await;
}

pub(crate) async fn table(peer: &Channel, codec: u8) {
    until_codec_read(peer, 0x0124).await;
    peer.send(&[11, 1, 1, 0, 2, codec, 0]).await.unwrap();
}

pub(crate) async fn subscriptions(peer: &Channel) -> Result<()> {
    for handle in [28, 31, 34, 37] {
        expect(peer, &[18, handle, 1, 1, 0]).await;
        peer.send(&[19]).await?;
    }
    expect(peer, &[82, 24, 1, 1, 1, 0, 7]).await;
    Ok(())
}

#[tokio::test]
async fn dictation_discovers_the_current_handles_before_writing() -> Result<()> {
    // AirPods Pro 3 can report a later handle than the start of the final read.
    for error_handle in [0x0124, 0x0200] {
        let (client, peer) = Channel::pair()?;
        let (service, ()) = tokio::try_join!(discover(client), async {
            until_codec_read(&peer, error_handle).await;
            peer.send(&[11, 1, 1, 0, 2, 7, 0]).await?;
            subscriptions(&peer).await
        })?;
        assert_eq!(
            [service.start, service.stop, service.audio, service.event],
            [283, 286, 289, 292]
        );
    }
    Ok(())
}

async fn discovery_error(
    task: tokio::task::JoinHandle<Result<Service>>,
    peer: &Channel,
) -> Result<anyhow::Error> {
    let error = timeout(Duration::from_secs(1), task)
        .await??
        .err()
        .context("Discovery unexpectedly succeeded")?;
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    Ok(error)
}

#[tokio::test]
async fn dictation_rejects_unrelated_or_malformed_end_markers() -> Result<()> {
    for reply in [
        &[1, 8, 35, 1, 10][..], // before the requested range
        &[1, 4, 0, 2, 10],      // another request
        &[1, 8, 0, 2, 1],       // Invalid Handle
        &[1, 8, 0, 2, 10, 0],   // trailing byte
    ] {
        let (client, peer) = Channel::pair()?;
        let task = tokio::spawn(discover(client));
        declarations(&peer).await;
        peer.send(reply).await?;
        assert!(!discovery_error(task, &peer).await?.is::<Unsupported>());
    }
    Ok(())
}

#[tokio::test]
async fn dictation_rejects_an_incomplete_table_before_looking_up_descriptors() -> Result<()> {
    let (client, peer) = Channel::pair()?;
    let task = tokio::spawn(discover(client));
    expect(&peer, &[8, 1, 0, 255, 255, 3, 40]).await;
    let mut start_only = vec![9, 21, 20, 1, 0x16, 21, 1];
    start_only.extend(UUIDS[2].to_le_bytes());
    peer.send(&start_only).await?;
    expect(&peer, &[8, 21, 1, 255, 255, 3, 40]).await;
    peer.send(&[1, 8, 0, 2, 10]).await?;
    assert!(discovery_error(task, &peer).await?.is::<Unsupported>());
    Ok(())
}

#[tokio::test]
async fn dictation_distinguishes_a_missing_descriptor_from_a_failed_read() -> Result<()> {
    for (reply, missing) in [
        ([1, 4, 28, 1, 10], true), // Attribute Not Found
        ([5, 1, 28, 1, 1], false), // truncated list
        ([1, 4, 28, 1, 1], false), // Invalid Handle
    ] {
        let (client, peer) = Channel::pair()?;
        let task = tokio::spawn(discover(client));
        declarations(&peer).await;
        peer.send(&[1, 8, 36, 1, 10]).await?;
        expect(&peer, &[4, 28, 1, 28, 1]).await;
        peer.send(&reply).await?;
        assert_eq!(
            discovery_error(task, &peer).await?.is::<Unsupported>(),
            missing
        );
    }
    Ok(())
}

#[tokio::test]
async fn dictation_declines_other_codecs_without_any_write() -> Result<()> {
    let (client, peer) = Channel::pair()?;
    let task = tokio::spawn(discover(client));
    table(&peer, 9).await;
    assert!(discovery_error(task, &peer).await?.is::<Unsupported>());
    Ok(())
}

#[tokio::test]
async fn dictation_does_not_rule_out_opus_after_a_failed_or_truncated_read() -> Result<()> {
    for reply in [&[1, 10, 21, 1, 1][..], &[11, 1, 1, 0, 2, 7]] {
        let (client, peer) = Channel::pair()?;
        let task = tokio::spawn(discover(client));
        until_codec_read(&peer, 0x0124).await;
        peer.send(reply).await?;
        assert!(!discovery_error(task, &peer).await?.is::<Unsupported>());
    }
    Ok(())
}

use crate::microphone::{
    Phase, START, STOP, Start,
    tests::{Radio, armed},
};
use std::sync::Arc;
use tokio::sync::watch;

#[tokio::test]
async fn hd_trial_prepares_doap_only_with_fresh_consent() -> Result<()> {
    use crate::{
        bluetooth::Link,
        microphone::{Microphone, Request, pipewire::Capture},
    };
    let Some((_bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let pair = bluer::Address([1; 6]);
    let (link, _control) = Link::local(session.adapter("hci0")?.device(pair)?)?;
    let mut peers = peers();
    let mut mic = Microphone::default();
    mic.demo(false);
    mic.shutdown_link = Some(link);
    for dictation in [false, true] {
        mic.dictation = !dictation;
        mic.set(Request::Trial { dictation }, None).await?;
        let (demand, requests) = watch::channel(None);
        let _capture = Capture::new("Test".into(), Some(demand), &mic);
        if dictation {
            let (address, peer) = timeout(Duration::from_secs(1), peers.recv())
                .await?
                .unwrap();
            assert_eq!(address, pair);
            table(&peer, 7).await;
            subscriptions(&peer).await?;
            assert_eq!(serde_json::to_value(&mic)?["hdMicTrial"]["opus"], false);
        } else {
            tokio::task::yield_now().await;
            assert!(peers.try_recv().is_err());
        }
        assert!(requests.borrow().is_none());
        mic.set(Request::Off, None).await?;
    }
    Ok(())
}

#[tokio::test]
async fn dictation_selects_opus_only_for_the_enabled_pair_before_any_reader() -> Result<()> {
    use crate::{bluetooth::Link, microphone::pipewire::Capture};
    let Some((_bus, session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    let pair = bluer::Address([1; 6]);
    let (link, _control) = Link::local(session.adapter("hci0")?.device(pair)?)?;
    let mut peers = peers();
    let (mut mic, _packets) = armed();
    let (demand, requests) = watch::channel(None);
    let capture = |mic: &_, reusable: bool| {
        Capture::new("Test".into(), reusable.then(|| demand.clone()), mic)
    };
    mic.shutdown_link = Some(link);
    let _no_consent = capture(&mic, true);
    mic.dictation = true;
    let _single_call = capture(&mic, false);
    let mut demo = mic.released();
    demo.dictation = true;
    let _demo = capture(&demo, true);
    tokio::task::yield_now().await;
    assert!(peers.try_recv().is_err());
    let input = capture(&mic, true);
    let (address, peer) = timeout(Duration::from_secs(1), peers.recv())
        .await?
        .unwrap();
    assert_eq!(address, pair);
    table(&peer, 7).await;
    subscriptions(&peer).await?;
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    peer.send(&[0x0a, 1, 0]).await?;
    expect(&peer, &[1, 10, 0, 0, 6]).await;
    assert!(requests.borrow().is_none());
    let state = serde_json::to_value(&mic)?;
    assert_eq!(state["hdMic"], "ready");
    assert!(state.get("hdMicDictating").is_none());
    drop(input);
    tokio::task::yield_now().await;
    assert!(peer.send(&[0x1d, 1, 0, 0]).await.is_err());

    // HD can also be disabled while the very first request is outstanding.
    let input = capture(&mic, true);
    let (_, pending) = timeout(Duration::from_secs(1), peers.recv())
        .await?
        .unwrap();
    expect(&pending, &[8, 1, 0, 255, 255, 3, 40]).await;
    drop(input);
    tokio::task::yield_now().await;
    assert!(pending.send(&[1, 8, 1, 0, 10]).await.is_err());
    mic.dictation = false;
    let _revoked = capture(&mic, true);
    tokio::task::yield_now().await;
    assert!(peers.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_does_not_restart_the_discovery_deadline_when_a_reader_arrives() -> Result<()> {
    let Some((_bus, _session)) = crate::session::isolated_bluez().await? else {
        return Ok(());
    };
    tokio::time::pause();
    let mut peers = peers();
    let before = tokio::time::Instant::now();
    let pair = bluer::Address([1; 6]);
    let pending = Preparation::new(pair);
    let (_, peer) = timeout(Duration::from_secs(1), peers.recv())
        .await?
        .unwrap();
    expect(&peer, &[8, 1, 0, 255, 255, 3, 40]).await;
    tokio::time::advance(Duration::from_millis(1800)).await;
    let request = tokio::spawn(Preparation::for_reader(pair, Some(pending)));
    let (address, fresh) = timeout(Duration::from_secs(1), peers.recv())
        .await?
        .unwrap();
    assert_eq!(address, pair);
    assert!((2000..=2001).contains(&before.elapsed().as_millis()));
    assert!(peer.send(&[1, 8, 1, 0, 10]).await.is_err());
    expect(&fresh, &[8, 1, 0, 255, 255, 3, 40]).await;
    assert!(request.await?.is_err());
    // The retry only gets the time remaining in the reader's two seconds.
    assert!((3800..=3801).contains(&before.elapsed().as_millis()));
    assert!(fresh.send(&[1, 8, 1, 0, 10]).await.is_err());
    assert!(peers.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_stop_precedes_mode_reset_and_fallback() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    let radio = Radio::default();
    let (demand, requested) = watch::channel(Some(Arc::new(Start {
        dictation: Some(service.clone()),
        ..Default::default()
    })));
    mic.worker.as_mut().unwrap().demand = Some(requested);
    mic.advance(Phase::Starting, &radio).await;
    assert_eq!(*radio.sent.borrow(), [MODE_ON]);
    assert!(mic.input().sender.is_none());
    service.begin().await?;
    expect(&peer, &[0x52, 27, 1, 1, 0]).await;
    mic.advance(Phase::Active, &radio).await;
    assert_eq!(serde_json::to_value(&mic)?["hdMicDictating"], true);
    let response = async {
        expect(&peer, &[0x52, 30, 1, 1, 0, 0]).await;
        assert_eq!(*radio.sent.borrow(), [MODE_ON]);
        peer.send(&[0x1b, 36, 1, 1, 0, 3, 0]).await.unwrap();
    };
    tokio::join!(mic.advance(Phase::Ready, &radio), response);
    assert_eq!(*radio.sent.borrow(), [MODE_ON, MODE_OFF]);
    demand.send_replace(Some(Arc::default()));
    mic.advance(Phase::Starting, &radio).await;
    mic.stop(&radio).await;
    assert_eq!(*radio.sent.borrow(), [MODE_ON, MODE_OFF, START, STOP]);
    Ok(())
}

#[tokio::test]
async fn dictation_shutdown_during_settle_restores_the_stem() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    let radio = Radio::default();
    let (_demand, requested) = watch::channel(Some(Arc::new(Start {
        dictation: Some(service),
        ..Default::default()
    })));
    mic.worker.as_mut().unwrap().demand = Some(requested);
    mic.advance(Phase::Starting, &radio).await;
    mic.pause(&radio).await;
    assert_eq!(*radio.sent.borrow(), [MODE_ON, MODE_OFF]);
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_ends_lingering_hd_before_turning_on() -> Result<()> {
    let (service, _peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    let radio = Radio::default();
    mic.advance(Phase::Starting, &radio).await;
    mic.advance(Phase::Active, &radio).await;
    mic.advance(Phase::Standby, &radio).await;
    let (_tx, request) = watch::channel(Some(Arc::new(Start {
        dictation: Some(service),
        ..Default::default()
    })));
    mic.worker.as_mut().unwrap().demand = Some(request);
    mic.advance(Phase::Starting, &radio).await;
    assert_eq!(*radio.sent.borrow(), [START, STOP, MODE_ON]);
    mic.stop(&radio).await;
    assert_eq!(*radio.sent.borrow(), [START, STOP, MODE_ON, MODE_OFF]);
    Ok(())
}

#[tokio::test]
async fn dictation_never_starts_aac_when_mode_reset_fails() -> Result<()> {
    struct FailsReset;
    impl crate::microphone::Transport for FailsReset {
        fn pair(&self) -> Option<bluer::Address> {
            Some("00:11:22:33:44:55".parse().unwrap())
        }
        async fn transmit(&self, frame: &[u8]) -> Result<()> {
            assert_eq!(frame, MODE_OFF);
            anyhow::bail!("Mode reset unavailable")
        }
    }
    let (service, _peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    let radio = Radio::default();
    let (_tx, request) = watch::channel(Some(Arc::new(Start {
        dictation: Some(service),
        ..Default::default()
    })));
    mic.worker.as_mut().unwrap().demand = Some(request);
    mic.advance(Phase::Starting, &radio).await;
    mic.advance(Phase::Ready, &FailsReset).await;
    assert!(mic.worker.is_none());
    assert_eq!(serde_json::to_value(&mic)?["hdMic"], "failed");
    struct Reconnected<'a>(&'a Radio, bluer::Address);
    impl crate::microphone::Transport for Reconnected<'_> {
        fn pair(&self) -> Option<bluer::Address> {
            Some(self.1)
        }
        async fn transmit(&self, frame: &[u8]) -> Result<()> {
            crate::microphone::Transport::transmit(self.0, frame).await
        }
    }
    let mut other = mic.released();
    other
        .available(&Reconnected(&radio, "00:11:22:33:44:66".parse()?), true)
        .await?;
    assert_eq!(*radio.sent.borrow(), [MODE_ON]);
    let mut same = other.released();
    let pair = Reconnected(&radio, "00:11:22:33:44:55".parse()?);
    same.available(&pair, true).await?;
    same.released().available(&pair, true).await?;
    assert_eq!(*radio.sent.borrow(), [MODE_ON, MODE_OFF]);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn dictation_does_not_block_off_while_stereo_recovers() -> Result<()> {
    use crate::microphone::Reopening;
    let (service, _peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    let radio = Radio::default();
    let (_tx, request) = watch::channel(Some(Arc::new(Start {
        dictation: Some(service),
        ..Default::default()
    })));
    mic.worker.as_mut().unwrap().demand = Some(request);
    mic.reopening.push(Reopening {
        pair: "00:11:22:33:44:55".parse()?,
        cancel: Arc::default(),
        task: tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(3)).await;
            false
        }),
    });
    timeout(
        Duration::from_millis(100),
        mic.advance(Phase::Starting, &radio),
    )
    .await?;
    assert!(radio.sent.borrow().is_empty());
    mic.stop(&radio).await;
    mic.finish_reopening().await;
    assert!(radio.sent.borrow().is_empty());
    Ok(())
}

#[tokio::test]
async fn dictation_mode_write_failure_releases_the_waiter_immediately() -> Result<()> {
    use crate::microphone::pipewire::{Capture, request_stream};
    struct Refused;
    impl crate::microphone::Transport for Refused {
        async fn transmit(&self, frame: &[u8]) -> Result<()> {
            assert_eq!(frame, MODE_ON);
            anyhow::bail!("Mode change unavailable")
        }
    }
    let (service, _peer) = Service::simulated()?;
    let (mut mic, _packets) = armed();
    let (tx, request) = watch::channel(None);
    mic.worker.as_mut().unwrap().demand = Some(request);
    let capture = Capture::new("Test".into(), Some(tx.clone()), &mic);
    let (events, mut phases) = tokio::sync::mpsc::channel(1);
    let worker = request_stream(events.reserve().await?, &tx, &capture, Some(service));
    let session = async { mic.advance(phases.recv().await.unwrap(), &Refused).await };
    let (accepted, ()) = tokio::join!(timeout(Duration::from_millis(200), worker), session);
    assert!(!accepted??);
    let radio = Radio::default();
    mic.advance(Phase::Ready, &radio).await;
    assert_eq!(*radio.sent.borrow(), [MODE_OFF]);
    Ok(())
}

// An indication with the full Service Changed range invalidates every handle.
const CHANGED: &[u8] = &[0x1d, 1, 0, 1, 0, 255, 255];

#[tokio::test]
async fn dictation_invalidates_an_outstanding_codec_read() -> Result<()> {
    let (client, peer) = Channel::pair()?;
    let task = tokio::spawn(discover(client));
    until_codec_read(&peer, 0x0124).await;
    peer.send(CHANGED).await?;
    expect(&peer, &[0x1e]).await;
    // The response can arrive after the table changed or the peer closed.
    let _ = peer.send(&[11, 1, 1, 0, 2, 7, 0]).await;
    assert!(timeout(Duration::from_secs(1), task).await??.is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_cannot_start_after_a_change_during_settle() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    peer.send(CHANGED).await?;
    assert!(service.begin().await.is_err());
    expect(&peer, &[0x1e]).await;
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_cannot_use_the_old_audio_or_stop_handle_after_a_change() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    service.begin().await?;
    expect(&peer, &[0x52, 27, 1, 1, 0]).await;
    peer.send(CHANGED).await?;
    peer.send(&[0x1b, 33, 1, 1, 0, 9]).await?;
    assert!(service.next().await.is_err());
    expect(&peer, &[0x1e]).await;
    assert!(
        timeout(Duration::from_secs(1), service.next())
            .await?
            .is_err()
    );
    let (mut mic, _packets) = armed();
    let radio = Radio::default();
    mic.dictating = Some(service);
    mic.send_stop(&radio).await;
    assert_eq!(*radio.sent.borrow(), [MODE_OFF]);
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_keeps_recording_after_a_change_outside_its_handles() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    service.begin().await?;
    expect(&peer, &[0x52, 27, 1, 1, 0]).await;
    peer.send(&[0x1d, 1, 0, 1, 0, 255, 0]).await?;
    peer.send(&[0x1b, 33, 1, 1, 0, 9]).await?;
    assert!(matches!(service.next().await?, Notification::Audio(_)));
    expect(&peer, &[0x1e]).await;
    Ok(())
}

#[tokio::test]
async fn dictation_cannot_retry_a_channel_invalidated_during_stop() -> Result<()> {
    let (service, peer) = Service::simulated()?;
    service.begin().await?;
    expect(&peer, &[0x52, 27, 1, 1, 0]).await;
    let changed = async {
        expect(&peer, &[0x52, 30, 1, 1, 0, 0]).await;
        peer.send(CHANGED).await.unwrap();
        expect(&peer, &[0x1e]).await;
    };
    let stop = timeout(Duration::from_millis(500), service.stop());
    let (stopped, ()) = tokio::join!(stop, changed);
    assert!(service.begin().await.is_err());
    assert!(stopped?.is_err());
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_discards_a_prepared_table_after_a_change_indication() -> Result<()> {
    let (client, peer) = Channel::pair()?;
    let (reader, waiting) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async { discover(client).await?.wait(waiting).await });
    table(&peer, 7).await;
    subscriptions(&peer).await?;
    peer.send(CHANGED).await?;
    expect(&peer, &[0x1e]).await;
    let _ = reader.send(());
    assert!(task.await?.is_err());
    Ok(())
}

#[tokio::test]
async fn dictation_rejects_audio_during_subscription_before_selecting_opus() -> Result<()> {
    let (client, peer) = Channel::pair()?;
    let task = tokio::spawn(discover(client));
    table(&peer, 7).await;
    for handle in [28, 31, 34, 37] {
        expect(&peer, &[18, handle, 1, 1, 0]).await;
        if handle == 37 {
            peer.send(&[0x1b, 33, 1, 1, 0, 9]).await?;
            let _ = peer.send(&[19]).await;
        } else {
            peer.send(&[19]).await?;
        }
    }
    assert!(task.await?.is_err());
    assert!(peer.try_recv(&mut [0; 16]).is_err());
    Ok(())
}
