use anyhow::{Context, Result};
use plasmapods::audio::{Sink, pause_routed};
use serde_json::json;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::mpsc,
    time::{Duration, timeout},
};
use zbus::connection::Builder;

struct Desktop;
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Desktop {
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "com.example.Music"
    }
}

struct Transport(mpsc::Sender<()>);
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Transport {
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        "Playing"
    }
    async fn pause(&self) {
        self.0.send(()).await.unwrap();
    }
}

#[tokio::test]
async fn pause_a_player_on_a_private_bus_by_desktop_entry() -> Result<()> {
    let mut daemon = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let address = BufReader::new(daemon.stdout.take().unwrap())
        .lines()
        .next_line()
        .await?
        .context("bus")?;
    let path = "/org/mpris/MediaPlayer2";
    let (tx, mut rx) = mpsc::channel(1);
    let _player = Builder::address(address.as_str())?
        .name("org.mpris.MediaPlayer2.Example")?
        .serve_at(path, Desktop)?
        .serve_at(path, Transport(tx))?
        .build()
        .await?;
    let client = Builder::address(address.as_str())?.build().await?;
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let sink = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let stream = json!({"sink":42,"corked":false,"properties":{"pipewire.access.portal.app_id":"com.example.Music"}});
    pause_routed(&client, &sink, &[stream]).await?;
    assert_eq!(timeout(Duration::from_secs(2), rx.recv()).await?, Some(()));
    daemon.kill().await?;
    Ok(())
}
