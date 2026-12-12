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

struct Transport(mpsc::Sender<&'static str>, bool);
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Transport {
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        if self.1 { "Playing" } else { "Paused" }
    }
    async fn pause(&mut self) {
        self.1 = false;
        self.0.send("Pause").await.unwrap();
    }
    async fn play(&mut self) {
        self.1 = true;
        self.0.send("Play").await.unwrap();
    }
    async fn next(&self) {
        self.0.send("Next").await.unwrap();
    }
}

#[tokio::test]
async fn pause_a_player_once_even_when_it_has_two_mpris_names() -> Result<()> {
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
    let player = Builder::address(address.as_str())?
        .name("org.mpris.MediaPlayer2.Example")?
        .serve_at(path, Desktop)?
        .serve_at(path, Transport(tx, true))?
        .build()
        .await?;
    player
        .request_name("org.mpris.MediaPlayer2.Example.instance1")
        .await?;
    let client = Builder::address(address.as_str())?.build().await?;
    let data = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let sink = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
    let stream = json!({"index":7,"sink":42,"corked":false,"properties":{"pipewire.access.portal.app_id":"com.example.Music"}});
    let ticket = pause_routed(&client, &sink, std::slice::from_ref(&stream))
        .await?
        .unwrap();
    assert_eq!(
        timeout(Duration::from_secs(2), rx.recv()).await?,
        Some("Pause")
    );
    assert!(
        timeout(Duration::from_millis(200), rx.recv())
            .await
            .is_err(),
        "Duplicate Pause call"
    );
    let mut paused = stream.clone();
    paused["corked"] = true.into();
    let mut moved = paused.clone();
    moved["sink"] = 19.into();
    assert!(!ticket.matches(&sink, &[moved]));
    assert!(!ticket.matches(&sink, &[paused.clone(), stream.clone()]));
    assert!(
        pause_routed(&client, &sink, std::slice::from_ref(&stream))
            .await?
            .is_none()
    );
    ticket.resume(&client, &sink, &[paused]).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), rx.recv()).await?,
        Some("Play")
    );
    plasmapods::audio::skip_routed(&client, &sink, &[stream], plasmapods::Press::Double).await?;
    assert_eq!(
        timeout(Duration::from_secs(2), rx.recv()).await?,
        Some("Next")
    );
    daemon.kill().await?;
    Ok(())
}
