use anyhow::{Context, Result, ensure};
use serde_json::Value;

use tokio::{
    process::Command,
    time::{Duration, timeout},
};

async fn pactl(args: &[&str]) -> Result<Vec<u8>> {
    let out = timeout(
        Duration::from_secs(2),
        Command::new("pactl").args(args).kill_on_drop(true).output(),
    )
    .await??;
    ensure!(out.status.success(), "Audio output unavailable");
    Ok(out.stdout)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sink {
    name: String,
    index: u64,
    pub volume: u8,
    raw: Option<u32>,
    pub codec: String,
    pub muted: bool,
    pub default_output: bool,
}
impl Sink {
    pub async fn find(address: bluer::Address) -> Result<Self> {
        let data = pactl(&["--format=json", "list", "sinks"]).await?;
        let list: Vec<Value> = serde_json::from_slice(&data)?;
        Self::select(&list, &address.to_string()).context("AirPods output unavailable")
    }
    pub async fn monitored(address: bluer::Address) -> Result<Self> {
        let mut sink = Self::find(address).await?;
        if let Ok(name) = pactl(&["get-default-sink"]).await {
            sink.default_output = name.trim_ascii() == sink.name.as_bytes();
        }
        Ok(sink)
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
        let channels = sink["volume"].as_object()?;
        let raw = channels.values().next()?["value"].as_u64()?;
        let volume = (raw.min(65536) * 100 + 32768) / 65536;
        let balanced = channels.values().all(|c| c["value"] == raw);
        let props = &sink["properties"];
        Some(Self {
            raw: (balanced && raw <= 65536).then_some(raw as u32),
            index: sink["index"].as_u64()?,
            name: sink["name"].as_str()?.into(),
            volume: volume.min(100) as u8,
            default_output: false,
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
            "output" if n == 1 => pactl(&["set-default-sink", &self.name]).await?,
            "mute" if n <= 1 => pactl(&["set-sink-mute", &self.name, &n.to_string()]).await?,
            _ => anyhow::bail!("Invalid audio value"),
        };
        Ok(())
    }
    pub fn routes_player(&self, streams: &[Value], player: &Player, unique: bool) -> bool {
        let mut active = false;
        for stream in streams {
            if stream["corked"] != false || !player.matches(&stream["properties"], unique) {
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

mod conversation;
pub use conversation::{Conversation, Fade};
mod playback;
pub use playback::{Paused, Playback, Player, Wear, pause_routed, skip_routed, streams};

pub fn italian_session() -> bool {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|value| value.split(['_', '-', '.', ':', '@']).next() == Some("it"))
}

pub async fn notify(language: u8, low_charge: Option<u8>) {
    let italian = language == 2 || (language == 0 && italian_session());
    let message = match (italian, low_charge) {
        (true, Some(level)) => format!("Batteria AirPods quasi scarica · {level}%"),
        (false, Some(level)) => format!("AirPods battery low · {level}%"),
        (true, None) => "AirPods connesse".into(),
        (false, None) => "AirPods connected".into(),
    };
    let _ = timeout(
        Duration::from_secs(3),
        Command::new("notify-send")
            .kill_on_drop(true)
            .args([
                "--app-name=PlasmaPods",
                "--icon=audio-headphones",
                "PlasmaPods",
                &message,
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
    let output = child.stdout.take().context("No output from pactl")?;
    let mut events = BufReader::new(output).lines();
    tx.send_replace(Sink::monitored(address).await.ok());
    while let Some(event) = events.next_line().await? {
        if ["on sink #", "on card #", "on server"]
            .iter()
            .any(|kind| event.contains(kind))
        {
            let current = Sink::monitored(address).await.ok();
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
