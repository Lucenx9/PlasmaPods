use anyhow::{Context, Result, ensure};
use serde_json::Value;
use tokio::{
    process::Command,
    time::{Duration, timeout},
};
use zbus::{Connection, Proxy, fdo::DBusProxy};

async fn pactl(args: &[&str]) -> Result<Vec<u8>> {
    let out = timeout(
        Duration::from_secs(2),
        Command::new("pactl").args(args).kill_on_drop(true).output(),
    )
    .await??;
    ensure!(out.status.success(), "Uscita audio non disponibile");
    Ok(out.stdout)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sink {
    name: String,
    index: u64,
    pub volume: u8,
    pub codec: String,
    pub muted: bool,
}
impl Sink {
    pub async fn find(address: bluer::Address) -> Result<Self> {
        let data = pactl(&["--format=json", "list", "sinks"]).await?;
        let list: Vec<Value> = serde_json::from_slice(&data)?;
        Self::select(&list, &address.to_string()).context("Uscita AirPods non disponibile")
    }
    pub fn select(list: &[Value], address: &str) -> Option<Self> {
        let id = address.replace(':', "_").to_ascii_uppercase();
        let sink = list.iter().find(|x| {
            x["name"].as_str().is_some_and(|name| {
                name.starts_with("bluez_output.")
                    && name
                        .split('.')
                        .nth(1)
                        .is_some_and(|mac| mac.eq_ignore_ascii_case(&id))
            })
        })?;
        let channel = sink["volume"].as_object()?.values().next()?;
        let volume = (channel["value"].as_u64()? * 100 + 32768) / 65536;
        let props = &sink["properties"];
        Some(Self {
            index: sink["index"].as_u64()?,
            name: sink["name"].as_str()?.into(),
            volume: volume.min(100) as u8,
            muted: sink["mute"].as_bool()?,
            codec: props["api.bluez5.codec"]
                .as_str()
                .or_else(|| props["bluetooth.codec"].as_str())
                .unwrap_or_default()
                .to_uppercase(),
        })
    }
    pub async fn set(&self, key: &str, n: u8) -> Result<()> {
        match key {
            "volume" if n <= 100 => {
                pactl(&["set-sink-volume", &self.name, &format!("{n}%")]).await?
            }
            "mute" if n <= 1 => pactl(&["set-sink-mute", &self.name, &n.to_string()]).await?,
            _ => anyhow::bail!("Valore audio non valido"),
        };
        Ok(())
    }
    pub fn routes(&self, streams: &[Value], pid: u32) -> bool {
        let mut active = false;
        for stream in streams {
            let owner = stream["properties"]["application.process.id"]
                .as_str()
                .and_then(|id| id.parse::<u32>().ok());
            if owner != Some(pid) || stream["corked"] != false {
                continue;
            }
            if stream["sink"].as_u64() != Some(self.index) {
                return false;
            }
            active = true;
        }
        active
    }
}

pub async fn pause(bus: &Connection, sink: &Sink) -> Result<()> {
    let data = pactl(&["--format=json", "list", "sink-inputs"]).await?;
    let streams: Vec<Value> = serde_json::from_slice(&data)?;
    let proxy = DBusProxy::new(bus).await?;
    let names = proxy.list_names().await?;
    for name in names
        .iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
    {
        let Ok(pid) = proxy
            .get_connection_unix_process_id(name.as_str().try_into()?)
            .await
        else {
            continue;
        };
        if !sink.routes(&streams, pid) {
            continue;
        }
        let player = Proxy::new(
            bus,
            name.as_str(),
            "/org/mpris/MediaPlayer2",
            "org.mpris.MediaPlayer2.Player",
        )
        .await?;
        if player
            .get_property::<String>("PlaybackStatus")
            .await
            .as_deref()
            == Ok("Playing")
        {
            player.call_noreply("Pause", &()).await?;
        }
    }
    Ok(())
}

pub async fn notify() {
    let _ = timeout(
        Duration::from_secs(3),
        Command::new("notify-send")
            .kill_on_drop(true)
            .args([
                "--app-name=PlasmaPods",
                "--icon=audio-headphones",
                "PlasmaPods",
                "AirPods connesse",
            ])
            .status(),
    )
    .await;
}

use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    sync::watch,
};

/// Stop the subscriber (and its child) when the Bluetooth session goes away.
pub fn monitor(address: bluer::Address) -> watch::Receiver<Option<Sink>> {
    let (tx, rx) = watch::channel(None);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _=tx.closed()=>return,
                _=listen(address,&tx)=>{}
            }
            tx.send_replace(None);
            tokio::select! {
                _=tx.closed()=>return,
                _=tokio::time::sleep(Duration::from_secs(8))=>{}
            }
        }
    });
    rx
}

async fn listen(address: bluer::Address, tx: &watch::Sender<Option<Sink>>) -> Result<()> {
    let mut child = Command::new("pactl")
        .arg("subscribe")
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let output = child.stdout.take().context("pactl senza stdout")?;
    let mut events = BufReader::new(output).lines();
    tx.send_replace(Sink::find(address).await.ok());
    while let Some(event) = events.next_line().await? {
        if event.contains("on sink #") || event.contains("on card #") {
            let current = Sink::find(address).await.ok();
            tx.send_if_modified(|previous| {
                if *previous == current {
                    return false;
                }
                *previous = current;
                true
            });
        }
    }
    Ok(())
}
