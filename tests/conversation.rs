use anyhow::Result;
use plasmapods::audio::{Conversation, Sink};
use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};
use tokio::time::{Duration, sleep, timeout};

// Run the async worker with only a fake pactl on its PATH.
#[test]
fn conversation_uses_only_the_matching_sink() -> Result<()> {
    if env::var_os("PLASMAPODS_FAKE_PULSE").is_some() {
        assert_eq!(env::var_os("PATH").unwrap(), env::current_dir()?);
        return exercise();
    }
    let dir = env::temp_dir().join(format!("plasmapods-audio-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let fake = dir.join("pactl");
    fs::write(
        &fake,
        r#"#!/bin/sh
set -eu
case "$1" in
--format=json)
    read -r level <volume
    printf '[{"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":%s}},"mute":false}]' "$level";;
get-default-sink)
    read -r name <default
    printf '%s\n' "$name";;
set-default-sink)
    test "$2" = bluez_output.00_11_22_33_44_55.1 || exit 1
    printf '%s\n' "$2" >default;;
set-sink-volume)
    test "$2" = 42 || exit 1
    printf '%s\n' "$3" >volume;;
*) exit 1;;
esac
"#,
    )?;
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700))?;
    let status = Command::new(env::current_exe()?)
        .current_dir(&dir)
        .env("PLASMAPODS_FAKE_PULSE", "1")
        .env("PATH", &dir)
        .status()?;
    fs::remove_dir_all(&dir)?;
    assert!(status.success());
    Ok(())
}

async fn wait_for(level: &str) -> Result<()> {
    timeout(Duration::from_secs(3), async {
        while fs::read_to_string("volume").unwrap_or_default().trim() != level {
            sleep(Duration::from_millis(15)).await;
        }
    })
    .await?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn exercise() -> Result<()> {
    fs::write("volume", "40000\n")?;
    let pair = "00:11:22:33:44:55".parse()?;
    fs::write("default", "alsa_output.builtin\n")?;
    let sink = Sink::monitored(pair).await?;
    assert!(!sink.default_output);
    assert!(sink.set("output", 0).await.is_err());
    assert!(Sink::find("00:11:22:33:44:56".parse()?).await.is_err());
    assert_eq!(fs::read_to_string("default")?, "alsa_output.builtin\n");
    sink.set("output", 1).await?;
    assert!(Sink::monitored(pair).await?.default_output);
    let worker = Conversation::new(pair);
    worker.limit(25, true).await;
    wait_for("16384").await?;
    worker.limit(15, false).await;
    wait_for("9830").await?;
    worker.limit(100, false).await;
    wait_for("40000").await?;
    worker.limit(25, true).await;
    wait_for("16384").await?;
    fs::write("volume", "12500\n")?;
    worker.limit(100, false).await;
    sleep(Duration::from_millis(350)).await;
    assert_eq!(fs::read_to_string("volume")?, "12500\n");
    worker.limit(15, true).await;
    wait_for("9830").await?;
    drop(worker);
    wait_for("12500").await
}
