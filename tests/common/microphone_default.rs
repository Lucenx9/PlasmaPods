use super::{Capture, Microphone, Phase, properties, wait_for_consumer};
use crate::{
    microphone::tests::{Radio, armed},
    session::lifecycle::pulse,
};
use anyhow::Result;
use plasmapods::audio::prefer_hd_input;
use std::fs;
use tokio::{
    io::AsyncBufReadExt,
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
    let node = properties("Pods", Some(&id));
    assert!(node.contains("node.name = PlasmaPods_HD_Auto "));
    assert!(node.contains(&format!("plasmapods.instance = \"{id}\"")));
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
        if [ -e read ]; then echo PlasmaPods_HD_Auto; else echo Other; : >read; fi;;
    *) exit 1;;
esac
"#,
    )?;
    prefer_hd_input("new").await?;
    assert_eq!(fs::read_to_string("writes")?, "set-default-source 42\n");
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
    prefer_hd_input("new").await?;
    assert_eq!(fs::read_to_string("writes")?, "set-default-source 42\n");
    fs::write("fail", "")?;
    fs::write("default", "Other\n")?;
    failure_during_capture().await?;
    assert!(prefer_hd_input("gone").await.is_err());
    assert_eq!(
        fs::read_to_string("writes")?,
        "set-default-source 42\n".repeat(2)
    );
    fs::remove_file("fail")?;
    prefer_hd_input("new").await?;
    assert_eq!(fs::read_to_string("default")?, "PlasmaPods_HD_Auto\n");
    cancel_on_shutdown().await?;
    Ok(())
}

const READER: &[u8] =
    b"stream state changed connecting -> paused\nstream state changed paused -> streaming\n";

async fn failure_during_capture() -> Result<()> {
    let (events, mut rx) = mpsc::channel(1);
    let _job = wait_for_consumer(
        &mut READER.lines(),
        &events,
        Phase::Ready,
        Some("new".into()),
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
        &mut READER.lines(),
        &events,
        Phase::Ready,
        Some("new".into()),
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
