use super::{Capture, Microphone, Phase, State, States, properties, wait_for_consumer};
use crate::{
    microphone::tests::{Radio, armed},
    session::lifecycle::pulse,
};
use anyhow::Result;
use plasmapods::audio::{DICTATION_AUTO, HD_AUTO, prefer_hd_input};
use std::fs;
use tokio::{
    sync::{mpsc, watch},
    time::{Duration, sleep, timeout},
};

#[test]
fn default_input_requires_permission_and_a_reusable_source() {
    let mut mic = Microphone::default();
    let capture = |mic: &Microphone| Capture::new("Pods".into(), Some(watch::channel(None).0), mic);
    assert!(capture(&mic).instance.is_none());
    mic.default_input = true;
    assert!(Capture::new("Pods".into(), None, &mic).instance.is_none());
    let id = capture(&mic).instance.unwrap();
    assert_ne!(id, capture(&mic).instance.unwrap());
    let node = properties("Pods", Some(&id), None);
    assert!(node.contains("node.name = PlasmaPods_HD_Auto "));
    assert!(node.contains(&format!("plasmapods.instance = \"{id}\"")));
}

#[test]
fn superwhisper_can_find_only_opted_in_sources() {
    let mut mic = Microphone::default();
    for auto in [false, true] {
        mic.default_input = auto;
        let mut input = Capture::new("Test".into(), Some(watch::channel(None).0), &mic);
        assert!(!input.properties().contains("pods_input."));
        input.dictation = Some(("00:11:22:33:44:55".parse().unwrap(), "test".into()));
        let props = input.properties();
        let name = if auto {
            "pods_input.plasmapods_auto"
        } else {
            "pods_input.plasmapods"
        };
        assert_eq!(
            props
                .split_once("node.name = ")
                .unwrap()
                .1
                .split_whitespace()
                .next(),
            Some(name)
        );
        assert!(props.contains("plasmapods.dictation = \"test\""));
        assert_eq!(props.contains("plasmapods.instance"), auto);
        assert!(!props.contains("pods.device.id"));
    }
}

#[test]
fn default_input_can_take_time_to_settle() -> Result<()> {
    pulse::isolated(delayed_confirmation)
}

#[tokio::main(flavor = "current_thread")]
async fn delayed_confirmation() -> Result<()> {
    fs::write(
        "pactl",
        r#"#!/bin/sh
case "$*" in
    '--format=json list sources')
        echo '[{"name":"PlasmaPods_HD_Auto","index":42,"properties":{"plasmapods.instance":"new"}}]';;
    'set-default-source 42') echo "$*" >>writes;;
    'get-default-source')
        name=Other
        if [ -e reads ] && [ ! -e stuck ]; then name=PlasmaPods_HD_Auto; fi
        echo "$name" >>reads
        echo "$name";;
    *) exit 1;;
esac
"#,
    )?;
    prefer_hd_input("new", HD_AUTO).await?;
    assert_eq!(fs::read_to_string("reads")?, "Other\nPlasmaPods_HD_Auto\n");
    assert_eq!(fs::read_to_string("writes")?, "set-default-source 42\n");

    fs::write("stuck", "")?;
    fs::remove_file("writes")?;
    fs::remove_file("reads")?;
    let result = timeout(Duration::from_secs(4), prefer_hd_input("new", HD_AUTO)).await?;
    assert_eq!(
        result.unwrap_err().to_string(),
        "Default input not confirmed"
    );
    assert!(fs::read_to_string("reads")?.starts_with("Other\nOther\n"));
    assert_eq!(fs::read_to_string("writes")?, "set-default-source 42\n");
    Ok(())
}

#[test]
fn superwhisper_default_uses_only_the_opted_in_input() -> Result<()> {
    pulse::isolated(dictation_selection)
}

#[tokio::main(flavor = "current_thread")]
async fn dictation_selection() -> Result<()> {
    fs::write(
        "pactl",
        r#"#!/bin/sh
case "$*" in
    '--format=json list sources')
        echo '[{"name":"pods_input.plasmapods","index":5,"properties":{"plasmapods.instance":"new"}},{"name":"pods_input.plasmapods_auto","index":7,"properties":{"plasmapods.instance":"old"}},{"name":"pods_input.plasmapods_auto","index":9,"properties":{"plasmapods.instance":"new"}}]';;
    'set-default-source 9') echo "$*" >>writes;;
    'get-default-source') echo pods_input.plasmapods_auto;;
    *) exit 1;;
esac
"#,
    )?;
    prefer_hd_input("new", DICTATION_AUTO).await?;
    assert_eq!(fs::read_to_string("writes")?, "set-default-source 9\n");
    Ok(())
}

#[test]
fn default_input_uses_only_the_current_source_once() -> Result<()> {
    pulse::isolated(selection)
}

#[tokio::main(flavor = "current_thread")]
async fn selection() -> Result<()> {
    // This PATH contains only the private lab's fake pactl.
    fs::write(
        "pactl",
        r#"#!/bin/sh
case "$*" in
    '--format=json list sources')
        if [ ! -e queried ]; then
            echo queried >queried
            echo '[]'
            exit 0
        fi
        echo '[{"name":"PlasmaPods_HD_Auto","index":12,"properties":{"plasmapods.instance":"old"}},{"name":"PlasmaPods_HD","index":13,"properties":{"plasmapods.instance":"new"}},{"name":"PlasmaPods_HD_Auto","index":42,"properties":{"plasmapods.instance":"new"}}]';;
    'set-default-source '*)
        echo "$*" >>writes
        [ ! -e fail ] || exit 1
        echo PlasmaPods_HD_Auto >default;;
    'get-default-source') read -r name <default; echo "$name";;
    *) exit 1;;
esac
"#,
    )?;
    fs::write("default", "Other\n")?;
    prefer_hd_input("new", HD_AUTO).await?;
    assert_eq!(fs::read_to_string("writes")?, "set-default-source 42\n");
    fs::write("fail", "")?;
    fs::write("default", "Other\n")?;
    failure_during_capture().await?;
    assert!(prefer_hd_input("gone", HD_AUTO).await.is_err());
    assert_eq!(
        fs::read_to_string("writes")?,
        "set-default-source 42\n".repeat(2)
    );
    fs::remove_file("fail")?;
    prefer_hd_input("new", HD_AUTO).await?;
    assert_eq!(fs::read_to_string("default")?, "PlasmaPods_HD_Auto\n");
    cancel_on_shutdown().await?;
    Ok(())
}

fn reader() -> States {
    let (tx, states) = mpsc::channel(1);
    tx.try_send(State::Streaming).unwrap();
    states
}

async fn failure_during_capture() -> Result<()> {
    let (events, mut rx) = mpsc::channel(1);
    let _job = wait_for_consumer(
        &mut reader(),
        &events,
        Phase::Ready,
        Some(("new".into(), HD_AUTO)),
    )
    .await?;
    assert_eq!(rx.recv().await, Some(Phase::Ready));
    let link = Radio::default();
    let (mut mic, _packets) = armed();
    mic.advance(Phase::Starting, &link).await;
    mic.advance(Phase::Active, &link).await;
    let event = timeout(Duration::from_secs(2), rx.recv()).await?.unwrap();
    mic.advance(event, &link).await;
    let state = serde_json::to_value(&mic)?;
    assert_eq!(state["hdMicDefaultFailed"], true);
    assert_eq!(state["hdMic"], "active");
    fs::write("default", "PlasmaPods_HD_Auto\n")?;
    let restored = timeout(Duration::from_secs(4), rx.recv()).await?.unwrap();
    mic.advance(restored, &link).await;
    let state = serde_json::to_value(&mic)?;
    assert!(state.get("hdMicDefaultFailed").is_none());
    assert_eq!(state["hdMic"], "active");
    mic.advance(event, &link).await;
    mic.stop(&link).await;
    assert!(
        serde_json::to_value(&mic)?
            .get("hdMicDefaultFailed")
            .is_none()
    );
    Ok(())
}

async fn cancel_on_shutdown() -> Result<()> {
    fs::remove_file("queried")?;
    fs::remove_file("writes")?;
    let (events, _rx) = mpsc::channel(1);
    let job = wait_for_consumer(
        &mut reader(),
        &events,
        Phase::Ready,
        Some(("new".into(), HD_AUTO)),
    )
    .await?;
    timeout(Duration::from_secs(2), async {
        while !fs::exists("queried").unwrap() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await?;
    drop(job);
    sleep(Duration::from_millis(200)).await;
    assert!(!fs::exists("writes")?);
    Ok(())
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn superwhisper_follows_the_card_without_triggering_a_recording() -> Result<()> {
    use super::{lab, run};
    let _bus = lab().await?;
    let (tx, packets) = mpsc::channel(8);
    let (events, mut phases) = mpsc::channel(4);
    let mic = Microphone::default();
    let (demand, request) = watch::channel(None);
    let mut capture = Capture::new("Test".into(), Some(demand), &mic);
    capture.dictation = Some(("00:11:22:33:44:55".parse()?, "test".into()));
    mic.card.send_replace(Some(86));
    capture.card = Some(mic.card.subscribe());
    let worker = tokio::spawn(run(packets, events, None, capture));
    assert_eq!(phases.recv().await, Some(Phase::Ready));
    for id in [Some(86), Some(91), None, Some(93)] {
        mic.card.send_replace(id);
        timeout(Duration::from_secs(2), visible_card(id)).await??;
        assert!(phases.try_recv().is_err());
    }
    let mut reader = super::read_source(64000, "pods_input.plasmapods").await?;
    assert_eq!(phases.recv().await, Some(Phase::Starting));
    request.borrow().as_ref().unwrap().notify_one();
    let feed = super::stream(tx, 800);
    assert_eq!(phases.recv().await, Some(Phase::Active));
    super::capture(&mut reader).await?;
    mic.card.send_replace(Some(95));
    timeout(Duration::from_secs(2), visible_card(Some(95))).await??;
    super::capture(&mut reader).await?;
    assert!(matches!(
        phases.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    reader.kill().await?;
    feed.abort();
    worker.abort();
    assert!(worker.await.unwrap_err().is_cancelled());
    Ok(())
}

async fn visible_card(expected: Option<u32>) -> Result<()> {
    loop {
        let dump = tokio::process::Command::new("pw-dump").output().await?;
        let nodes: Vec<serde_json::Value> = serde_json::from_slice(&dump.stdout)?;
        let source = nodes
            .iter()
            .filter(|node| node["type"] == "PipeWire:Interface:Node")
            .map(|node| &node["info"]["props"])
            .find(|props| props["node.name"] == "pods_input.plasmapods");
        if let Some(props) = source {
            let value = &props["pods.device.id"];
            let matches = match expected {
                Some(id) => value.as_u64() == Some(id.into()),
                None => value == "" || value.is_null(),
            };
            if matches {
                return Ok(());
            }
        }
        sleep(Duration::from_millis(20)).await;
    }
}

#[test]
fn superwhisper_needs_a_valid_card_id() {
    use plasmapods::audio::Sink;
    use serde_json::json;
    for (value, expected) in [
        (json!(7), Some(7)),
        (json!("8"), Some(8)),
        (json!(null), None),
        (json!(0), None),
        (json!(4294967295u64), None),
        (json!("42x"), None),
    ] {
        let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1",
            "properties":{"device.id":value,"object.id":99},"mute":false,
            "volume":{"left":{"value":100},"right":{"value":100}}});
        assert_eq!(
            Sink::select(&[data], "00:11:22:33:44:55")
                .unwrap()
                .device_id,
            expected
        );
    }
}

#[tokio::test]
async fn superwhisper_metadata_failure_keeps_the_call_and_retries_on_change() -> Result<()> {
    let (card, rx) = watch::channel(None);
    let (tx, mut applied) = mpsc::unbounded_channel();
    let update = |id| {
        tx.send(id)?;
        anyhow::ensure!(id != Some(9));
        Ok(())
    };
    let calls = async {
        for id in [Some(9), Some(10)] {
            card.send_replace(id);
            assert_eq!(applied.recv().await, Some(id));
        }
        Ok(Phase::Off)
    };
    assert_eq!(
        timeout(Duration::from_secs(1), super::with_card(rx, update, calls)).await??,
        Phase::Off
    );
    Ok(())
}
