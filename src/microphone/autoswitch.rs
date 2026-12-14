//! Optional, one-shot consent. The helper owns restoration even if our
//! process dies. Dropping its stdin signals the end of the HD session.
use anyhow::{Context, Result, ensure};
use bluer::Address;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    time::{Duration, timeout},
};

pub async fn acquire(pair: Option<Address>) -> Result<Option<Child>> {
    let Some(address) = pair else {
        return Ok(None);
    };
    timeout(Duration::from_secs(10), protect(address))
        .await
        .context("WirePlumber timeout")?
        .context("Stereo protection unavailable")
}

async fn protect(address: Address) -> Result<Option<Child>> {
    // Don't kill on drop: the helper must outlive the daemon to restore policy.
    let mut helper = Command::new("sh")
        .args(["-c", include_str!("autoswitch.sh")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut lines = BufReader::new(helper.stdout.take().unwrap()).lines();
    ensure!(lines.next_line().await?.as_deref() == Some("locked"));
    // A device-specific opt-out removes this loopback. In that case leave
    // policy alone, including the setting for other Bluetooth headsets.
    if !plasmapods::audio::headset_loopback(address).await? {
        return Ok(None);
    }
    helper.stdin.as_mut().unwrap().write_all(b"pause\n").await?;
    ensure!(lines.next_line().await?.as_deref() == Some("ready"));
    Ok(Some(helper))
}
