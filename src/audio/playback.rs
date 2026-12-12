use super::{Sink, pactl};
use anyhow::Result;
use serde_json::Value;
use std::collections::BTreeMap;
use tokio::time::{Duration, Instant};
use zbus::{Connection, Proxy, fdo::DBusProxy};
pub struct Player {
    pub pid: u32,
    pub desktop: String,
}

const MPRIS: &str = "/org/mpris/MediaPlayer2";

impl Player {
    pub(super) fn matches(&self, props: &Value, unique: bool) -> bool {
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

pub async fn streams() -> Result<Vec<Value>> {
    Ok(serde_json::from_slice(
        &pactl(&["--format=json", "list", "sink-inputs"]).await?,
    )?)
}

async fn transport<'a>(bus: &'a Connection, owner: &'a str) -> zbus::Result<Proxy<'a>> {
    Proxy::new(bus, owner, MPRIS, "org.mpris.MediaPlayer2.Player").await
}

fn unique(players: &BTreeMap<String, Player>, owner: &str, player: &Player) -> bool {
    !players
        .iter()
        .any(|(id, other)| id != owner && other.desktop == player.desktop)
}

async fn playing(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
) -> Result<Vec<(String, Option<u64>)>> {
    let players = players(bus).await?;
    let mut targets = Vec::new();
    for (owner, player) in &players {
        let distinct = unique(&players, owner, player);
        if !sink.routes_player(streams, player, distinct) {
            continue;
        }
        let Ok(proxy) = transport(bus, owner).await else {
            continue;
        };
        if proxy
            .get_property::<String>("PlaybackStatus")
            .await
            .as_deref()
            != Ok("Playing")
        {
            continue;
        }
        let mut active = streams
            .iter()
            .filter(|s| s["corked"] == false && player.matches(&s["properties"], distinct));
        let index = active
            .next()
            .and_then(|s| s["index"].as_u64())
            .filter(|_| active.next().is_none());
        targets.push((owner.clone(), index));
    }
    Ok(targets)
}

pub async fn skip_routed(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
    press: crate::Press,
) -> Result<()> {
    let targets = playing(bus, sink, streams).await?;
    if let [(owner, _)] = targets.as_slice() {
        let method = match press {
            crate::Press::Double => "Next",
            crate::Press::Triple => "Previous",
        };
        transport(bus, owner)
            .await?
            .call_noreply(method, &())
            .await?;
    }
    Ok(())
}

pub struct Paused {
    owner: String,
    output: String,
    index: u64,
    stream: u64,
    when: Instant,
}

impl Paused {
    pub fn matches(&self, sink: &Sink, streams: &[Value]) -> bool {
        self.when.elapsed() < Duration::from_secs(30)
            && self.output == sink.name
            && self.index == sink.index
            && streams.iter().all(|s| s["corked"] == true)
            && streams
                .iter()
                .any(|s| s["index"] == self.stream && s["sink"] == self.index)
    }

    pub async fn resume(self, bus: &Connection, sink: &Sink, streams: &[Value]) -> Result<()> {
        if !self.matches(sink, streams) {
            return Ok(());
        }
        let players = players(bus).await?;
        let Some(player) = players.get(&self.owner) else {
            return Ok(());
        };
        let distinct = unique(&players, &self.owner, player);
        if !streams
            .iter()
            .any(|s| s["index"] == self.stream && player.matches(&s["properties"], distinct))
        {
            return Ok(());
        }
        let proxy = transport(bus, &self.owner).await?;
        if proxy.get_property::<String>("PlaybackStatus").await? == "Paused"
            && self.matches(sink, streams)
        {
            proxy.call_noreply("Play", &()).await?;
        }
        Ok(())
    }
}

pub async fn pause_routed(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
) -> Result<Option<Paused>> {
    let targets = playing(bus, sink, streams).await?;
    let mut paused = None;
    for (owner, stream) in &targets {
        let proxy = transport(bus, owner).await?;
        if proxy.call::<_, _, ()>("Pause", &()).await.is_ok() && targets.len() == 1 {
            paused = stream.map(|stream| Paused {
                owner: owner.clone(),
                output: sink.name.clone(),
                index: sink.index,
                stream,
                when: Instant::now(),
            });
        }
    }
    Ok(paused)
}

#[derive(Default)]
pub struct Playback {
    recent: Option<(u8, Paused)>,
    last_press: Option<(crate::Press, Instant)>,
}

pub enum Wear {
    Removed { before: u8, resume: bool },
    Reinserted(u8),
}
impl Wear {
    pub fn change(
        before: Option<u8>,
        after: Option<u8>,
        pause: bool,
        resume: bool,
    ) -> Option<Self> {
        let (before, after) = (before?, after?);
        match before.cmp(&after) {
            std::cmp::Ordering::Greater if pause => Some(Self::Removed { before, resume }),
            std::cmp::Ordering::Less if resume => Some(Self::Reinserted(after)),
            _ => None,
        }
    }
}

impl Playback {
    pub fn cancel_resume(&mut self) {
        self.recent = None
    }

    pub async fn wear(
        &mut self,
        bus: &Connection,
        address: bluer::Address,
        change: Wear,
    ) -> Result<()> {
        match change {
            Wear::Removed { before, resume } => {
                let sink = Sink::find(address).await?;
                let streams = streams().await?;
                if let Some(ticket) = pause_routed(bus, &sink, &streams).await? {
                    self.recent = resume.then_some((before, ticket));
                }
            }
            Wear::Reinserted(after) => {
                if self.recent.as_ref().is_none_or(|(count, _)| after < *count) {
                    return Ok(());
                }
                let Some((_, ticket)) = self.recent.take() else {
                    return Ok(());
                };
                let sink = Sink::find(address).await?;
                ticket.resume(bus, &sink, &streams().await?).await?;
            }
        }
        Ok(())
    }

    pub async fn skip(
        &mut self,
        bus: &Connection,
        address: bluer::Address,
        press: crate::Press,
    ) -> Result<()> {
        if self.last_press.is_some_and(|(last, time)| {
            last == press && time.elapsed() < Duration::from_millis(350)
        }) {
            return Ok(());
        }
        self.last_press = Some((press, Instant::now()));
        self.cancel_resume();
        let sink = Sink::find(address).await?;
        skip_routed(bus, &sink, &streams().await?, press).await
    }
}
