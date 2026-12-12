use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::BTreeMap;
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
    ensure!(out.status.success(), "Audio output unavailable");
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
        Self::select(&list, &address.to_string()).context("AirPods output unavailable")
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

pub struct Player {
    pub pid: u32,
    pub desktop: String,
}

const MPRIS: &str = "/org/mpris/MediaPlayer2";

impl Player {
    fn matches(&self, props: &Value, unique: bool) -> bool {
        let app = self.desktop.trim_end_matches(".desktop");
        let fallback = unique && !app.is_empty();
        // A sandbox PID may refer to a different process on the host.
        if let Some(id) = props["pipewire.access.portal.app_id"]
            .as_str()
            .filter(|id| !id.is_empty())
        {
            return fallback && id == app;
        }
        let pid = props["application.process.id"]
            .as_str()
            .and_then(|id| id.parse().ok());
        if pid == Some(self.pid) {
            return true;
        }
        let Some(binary) = props["application.process.binary"].as_str() else {
            return false;
        };
        fallback && (app == binary || app == format!("{binary}_{binary}"))
    }

    async fn lookup(bus: &Connection, dbus: &DBusProxy<'_>, name: &str) -> Result<(Self, String)> {
        let owner = dbus.get_name_owner(name.try_into()?).await?.to_string();
        let pid = dbus
            .get_connection_unix_process_id(owner.as_str().try_into()?)
            .await?;
        let root = Proxy::new(bus, owner.as_str(), MPRIS, "org.mpris.MediaPlayer2").await?;
        let desktop = root
            .get_property::<String>("DesktopEntry")
            .await
            .unwrap_or_default();
        Ok((Self { pid, desktop }, owner))
    }
}

async fn pause_playing(bus: &Connection, owner: &str) -> Result<()> {
    let player = Proxy::new(bus, owner, MPRIS, "org.mpris.MediaPlayer2.Player").await?;
    if player.get_property::<String>("PlaybackStatus").await? == "Playing" {
        player.call_noreply("Pause", &()).await?;
    }
    Ok(())
}

pub async fn pause(bus: &Connection, sink: &Sink) -> Result<()> {
    let data = pactl(&["--format=json", "list", "sink-inputs"]).await?;
    let streams: Vec<Value> = serde_json::from_slice(&data)?;
    pause_routed(bus, sink, &streams).await
}

async fn players(bus: &Connection) -> Result<BTreeMap<String, Player>> {
    let proxy = DBusProxy::new(bus).await?;
    let names = proxy.list_names().await?;
    let mut players = BTreeMap::new();
    for name in names
        .iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
    {
        if let Ok((player, owner)) = Player::lookup(bus, &proxy, name.as_str()).await {
            players.insert(owner, player);
        }
    }
    Ok(players)
}

pub async fn pause_routed(bus: &Connection, sink: &Sink, streams: &[Value]) -> Result<()> {
    let players = players(bus).await?;
    for (owner, player) in &players {
        let unique = !players
            .iter()
            .any(|(id, other)| id != owner && other.desktop == player.desktop);
        if sink.routes_player(streams, player, unique) {
            let _ = pause_playing(bus, owner).await;
        }
    }
    Ok(())
}

fn italian_session() -> bool {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.is_empty())
        .is_some_and(|value| value.split(['_', '-', '.', ':', '@']).next() == Some("it"))
}

pub async fn notify(language: u8) {
    let italian = language == 2 || (language == 0 && italian_session());
    let _ = timeout(
        Duration::from_secs(3),
        Command::new("notify-send")
            .kill_on_drop(true)
            .args([
                "--app-name=PlasmaPods",
                "--icon=audio-headphones",
                "PlasmaPods",
                if italian {
                    "AirPods connesse"
                } else {
                    "AirPods connected"
                },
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
