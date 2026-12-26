use super::{
    Phase, START, STOP,
    playback_reopen::{Headset, capture, suspends},
    tests::armed,
};
use crate::session::lifecycle::pulse;
use anyhow::Result;
use std::{fs, os::unix::fs::PermissionsExt};
use tokio::time::{Duration, sleep, timeout};

// Stays running like the real player, but only if it is fed zeros for longer than
// a pipe holds.
const PLAYER: &str = r#"#!/bin/sh
test "$(/usr/bin/head -c 4 | /usr/bin/od -An -tx1)" = " 00 00 00 00" || exit 1
test "$(/usr/bin/head -c 200000 | /usr/bin/wc -c)" = 200000 || exit 1
echo "$*" >arguments
echo $$ >pid
/bin/mv pid player
exec /bin/sleep 30
"#;

fn install() -> Result<()> {
    fs::write("volume", "32768\n")?;
    fs::write("pw-cat", PLAYER)?;
    fs::set_permissions("pw-cat", fs::Permissions::from_mode(0o700))?;
    Ok(())
}

async fn player() -> Result<String> {
    timeout(Duration::from_secs(3), async {
        loop {
            if let Ok(pid) = fs::read_to_string("player") {
                return pid.trim().to_owned();
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .map_err(|_| anyhow::anyhow!("nothing keeps the stereo output awake"))
}

// A killed child is a zombie until it is reaped.
fn running(pid: &str) -> bool {
    fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z "))
}

async fn stopped(pid: &str) -> Result<()> {
    timeout(Duration::from_millis(500), async {
        while running(pid) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await?;
    Ok(())
}

// With no A2DP packets for about two seconds, AirPods Pro 3 drop part of the uplink.
#[test]
fn silence_keeps_the_stereo_output_awake_only_during_capture() -> Result<()> {
    pulse::isolated(silent_calls)
}

#[tokio::main(flavor = "current_thread")]
async fn silent_calls() -> Result<()> {
    install()?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    for end in [Phase::Ready, Phase::Unmanaged, Phase::Standby, Phase::Off] {
        assert!(!fs::exists("player")?, "silence without capture");
        mic.advance(Phase::Starting, &link).await;
        let pid = player().await?;
        let arguments = fs::read_to_string("arguments")?;
        // The output's own index, never its name or the default output.
        assert!(arguments.contains("--target=42 "), "{arguments}");
        for property in [
            "node.name = PlasmaPods_Silence",
            "node.dont-reconnect = true",
            "node.dont-fallback = true",
            "node.dont-move = true",
        ] {
            assert!(arguments.contains(property), "{property}: {arguments}");
        }
        mic.advance(Phase::Active, &link).await;
        sleep(Duration::from_millis(100)).await;
        assert!(running(&pid), "silence ended before capture");
        mic.advance(end, &link).await;
        stopped(&pid).await?;
        assert_eq!(suspends(), "", "restarted under a playing stream");
        fs::remove_file("player")?;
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
    install()?;
    let refused = Headset {
        fail: true,
        ..Default::default()
    };
    let (mut mic, _packets) = armed();
    mic.advance(Phase::Starting, &refused).await;
    sleep(Duration::from_millis(300)).await;
    assert!(!fs::exists("player")?, "silence without a START");
    // Hands-free mode has no A2DP stream to keep awake. Capture must not depend on it.
    fs::write("headset", "32768\n")?;
    let link = Headset::default();
    let (mut mic, _packets) = armed();
    capture(&mut mic, &link).await;
    sleep(Duration::from_millis(500)).await;
    assert!(!fs::exists("player")?, "silence in the headset profile");
    assert_eq!(mic.phase, Some(Phase::Active));
    Ok(())
}
