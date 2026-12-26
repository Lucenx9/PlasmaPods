use super::{
    Phase, START, STOP,
    playback_reopen::{Headset, capture, suspends},
    tests::armed,
};
use crate::session::lifecycle::pulse;
use anyhow::Result;
use plasmapods::audio;
use serde_json::Value;
use std::fs;
use tokio::{
    io::AsyncReadExt,
    process::Command,
    time::{Duration, sleep, timeout},
};

// With no A2DP packets for about two seconds, AirPods Pro 3 drop part of the uplink.
#[test]
fn silence_keeps_the_stereo_output_awake_only_during_capture() -> Result<()> {
    pulse::isolated(silent_calls)
}

#[tokio::main(flavor = "current_thread")]
async fn silent_calls() -> Result<()> {
    fs::write("volume", "32768\n")?;
    let properties = audio::silence_properties("00:11:22:33:44:55".parse()?).await?;
    for property in [
        "target.object = 42\n",
        "node.name = PlasmaPods_Silence",
        "node.dont-reconnect = true",
        "node.dont-fallback = true",
        "node.dont-move = true",
        "state.restore-props = false",
        "state.restore-target = false",
    ] {
        assert!(properties.contains(property), "{property}: {properties}");
    }

    // Stop at the synthetic Pulse lookup. The private lab below follows the
    // request all the way to a real stream.
    fs::write("hold-read", "")?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    for end in [Phase::Ready, Phase::Unmanaged, Phase::Standby, Phase::Off] {
        assert!(mic.silence.is_empty());
        capture(&mut mic, &link).await;
        timeout(Duration::from_secs(2), async {
            while !fs::exists("held-read").unwrap() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        assert!(!mic.silence.is_empty());
        mic.advance(end, &link).await;
        assert!(mic.silence.is_empty());
        assert_eq!(suspends(), "");
        fs::remove_file("held-read")?;
    }
    assert_eq!(*link.sent.borrow(), [START, STOP].repeat(3));
    Ok(())
}

#[test]
fn silence_needs_a_stereo_output_and_a_sent_start() -> Result<()> {
    pulse::isolated(no_silence)
}

#[tokio::main(flavor = "current_thread")]
async fn no_silence() -> Result<()> {
    fs::write("volume", "32768\n")?;
    let refused = Headset {
        fail: true,
        ..Default::default()
    };
    let (mut mic, _packets) = armed();
    mic.advance(Phase::Starting, &refused).await;
    assert!(mic.silence.is_empty(), "silence without a START");
    // Hands-free mode has no A2DP stream to keep awake. Capture must not depend on it.
    fs::write("headset", "32768\n")?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    capture(&mut mic, &link).await;
    assert!(
        audio::silence_properties("00:11:22:33:44:55".parse()?)
            .await
            .is_err()
    );
    assert_eq!(mic.phase, Some(Phase::Active));
    Ok(())
}

async fn node(name: &str, present: bool) -> Result<Value> {
    timeout(Duration::from_secs(2), async {
        loop {
            let dump = Command::new("pw-dump").output().await?;
            anyhow::ensure!(dump.status.success());
            let nodes: Vec<Value> = serde_json::from_slice(&dump.stdout)?;
            let found = nodes.into_iter().find(|node| {
                node["type"] == "PipeWire:Interface:Node"
                    && node["info"]["props"]["node.name"] == name
            });
            if found.is_some() == present {
                return Ok(found.unwrap_or_default());
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await?
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn private_silence() -> Result<()> {
    let runtime = std::env::var("PLASMAPODS_MIC_LAB")?;
    assert_eq!(runtime, std::env::var("PIPEWIRE_RUNTIME_DIR")?);
    let tools = std::path::Path::new(&runtime).join("tools");
    assert_eq!(tools, std::env::current_dir()?);
    pulse::install(&tools)?;
    fs::write("volume", "32768\n")?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    let mut sink = Command::new("pw-record")
        .args(["--raw", "--rate=48000", "--format=s16", "--channels=2", "--target=0", "-P"])
        .arg("{ node.name = QuietSink media.class = Audio/Sink node.virtual = true adapter.auto-port-config = { mode = dsp monitor = false position = preserve } }")
        .arg("-")
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true).spawn()?;
    let props = &node("QuietSink", true).await?["info"]["props"];
    let serial = props["object.serial"].as_u64().unwrap();
    fs::write("index", format!("{serial}\n"))?;

    // No link on the first attempt. Only the player should time out.
    capture(&mut mic, &link).await;
    node("PlasmaPods_Silence", true).await?;
    timeout(Duration::from_secs(5), mic.silence.join_next())
        .await?
        .unwrap()?;
    node("PlasmaPods_Silence", false).await?;
    assert_eq!(mic.phase, Some(Phase::Active));
    assert_eq!(*link.sent.borrow(), [START]);
    mic.advance(Phase::Ready, &link).await;

    for end in [Phase::Ready, Phase::Unmanaged, Phase::Standby, Phase::Off] {
        node("PlasmaPods_Silence", false).await?;
        mic.advance(Phase::Starting, &link).await;
        let props = &node("PlasmaPods_Silence", true).await?["info"]["props"];
        assert_eq!(props["target.object"], serial);
        for key in [
            "node.dont-fallback",
            "node.dont-move",
            "node.dont-reconnect",
        ] {
            assert_eq!(props[key], true, "{key}");
        }
        for port in ["FL", "FR"] {
            let status = Command::new("pw-link")
                .args([
                    "PlasmaPods_Silence:output_MONO",
                    &format!("QuietSink:playback_{port}"),
                ])
                .status()
                .await?;
            assert!(status.success());
        }
        mic.advance(Phase::Active, &link).await;
        let mut silence = vec![1; 32768];
        timeout(
            Duration::from_secs(2),
            sink.stdout.as_mut().unwrap().read_exact(&mut silence),
        )
        .await??;
        assert!(silence.iter().all(|&b| b == 0));
        node("PlasmaPods_Silence", true).await?;
        mic.advance(end, &link).await;
        node("PlasmaPods_Silence", false).await?;
        assert_eq!(suspends(), "");
    }
    assert_eq!(*link.sent.borrow(), [START, STOP].repeat(4));
    sink.kill().await?;
    Ok(())
}
