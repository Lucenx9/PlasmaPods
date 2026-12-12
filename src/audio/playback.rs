use super::{Sink, pactl, remote_player};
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
        if remote_player(&self.desktop) || super::remote_stream(props) {
            return false;
        }
        let app = self.desktop.trim_end_matches(".desktop");
        let fallback = unique && !app.is_empty();
        // A sandbox PID may refer to a different process on the host.
        if let Some(id) = props["pipewire.access.portal.app_id"]
            .as_str()
            .filter(|id| !id.is_empty())
        {
            return fallback && id == app;
        }
        self.matches_native(props, fallback, app)
    }

    fn matches_native(&self, props: &Value, fallback: bool, app: &str) -> bool {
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

    async fn lookup(bus: &Connection, dbus: &DBusProxy<'_>, owner: &str) -> Result<Self> {
        let pid = dbus
            .get_connection_unix_process_id(owner.try_into()?)
            .await?;
        let root = Proxy::new(bus, owner, MPRIS, "org.mpris.MediaPlayer2").await?;
        let desktop = root
            .get_property::<String>("DesktopEntry")
            .await
            .unwrap_or_default();
        Ok(Self { pid, desktop })
    }
}

async fn players(bus: &Connection) -> Result<BTreeMap<String, Player>> {
    let proxy = DBusProxy::new(bus).await?;
    let names = proxy.list_names().await?;
    let mut owners = BTreeMap::new();
    for name in names
        .iter()
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
    {
        let owner = proxy.get_name_owner(name.as_ref()).await?.to_string();
        *owners.entry(owner).or_insert(false) |= remote_player(name.as_str());
    }
    let mut players = BTreeMap::new();
    for (owner, remote) in owners {
        if !remote {
            let player = Player::lookup(bus, &proxy, &owner).await?;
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

fn owner_of(players: &BTreeMap<String, Player>, stream: &Value) -> Option<String> {
    let mut matched = players
        .iter()
        .filter(|(_, player)| player.matches(&stream["properties"], true));
    let (owner, _) = matched.next()?;
    matched.next().is_none().then(|| owner.clone())
}

async fn playing(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
) -> Result<Option<(String, u64)>> {
    let inputs = sink.active_inputs(streams).unwrap_or_default();
    let [stream] = inputs.as_slice() else {
        return Ok(None);
    };
    let Some(index) = stream["index"].as_u64() else {
        return Ok(None);
    };
    let players = players(bus).await?;
    let Some(owner) = owner_of(&players, stream) else {
        return Ok(None);
    };
    if !sink.routes_player(streams, &players[&owner], true) {
        return Ok(None);
    }
    let proxy = transport(bus, &owner).await?;
    let status = proxy.get_property::<String>("PlaybackStatus").await?;
    Ok((status == "Playing").then_some((owner, index)))
}

pub async fn skip_routed(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
    press: crate::Press,
) -> Result<()> {
    if let Some((owner, _)) = playing(bus, sink, streams).await? {
        let method = match press {
            crate::Press::Double => "Next",
            crate::Press::Triple => "Previous",
        };
        transport(bus, &owner)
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
        let stream = streams.iter().find(|s| s["index"] == self.stream);
        if stream.and_then(|s| owner_of(&players, s)).as_ref() != Some(&self.owner) {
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
    let Some((owner, stream)) = playing(bus, sink, streams).await? else {
        return Ok(None);
    };
    transport(bus, &owner)
        .await?
        .call::<_, _, ()>("Pause", &())
        .await?;
    // A successful method reply alone doesn't prove the player accepted Pause.
    if transport(bus, &owner)
        .await?
        .get_property::<String>("PlaybackStatus")
        .await?
        != "Paused"
    {
        return Ok(None);
    }
    Ok(Some(Paused {
        owner,
        output: sink.name.clone(),
        index: sink.index,
        stream,
        when: Instant::now(),
    }))
}

#[derive(Default)]
pub struct Playback {
    recent: Option<(u8, Paused)>,
    speech: Option<(Instant, Option<Paused>)>,
    last_press: Option<(crate::Press, Instant)>,
}

#[derive(Clone, Copy)]
pub struct Speech {
    pub mode: u8,
    pub limit: u8,
    pub start: bool,
    pub resume: bool,
}

#[derive(Clone, Copy)]
pub struct PausePolicy {
    pub enabled: bool,
    pub resume: bool,
    pub last_only: bool,
}

pub enum Wear {
    Removed { before: u8, resume: bool },
    Reinserted(u8),
}
impl Wear {
    pub fn with_policy(before: Option<u8>, after: Option<u8>, policy: PausePolicy) -> Option<Self> {
        Self::change(
            before,
            after,
            policy.enabled && (!policy.last_only || after == Some(0)),
            policy.resume,
        )
    }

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

    pub fn cancel_conversation(&mut self) {
        self.speech = None;
    }

    pub async fn conversation(
        &mut self,
        bus: &Connection,
        worker: &super::Conversation,
        speech: Speech,
    ) -> Result<()> {
        let Speech {
            mode,
            limit,
            start,
            resume,
        } = speech;
        match mode {
            0 => worker.limit(limit, start).await,
            1 => worker.relative(limit, start).await,
            2 if limit == 100 => {
                if let Some((_, Some(ticket))) = self.speech.take()
                    && resume
                {
                    let sink = Sink::find(worker.address).await?;
                    ticket.resume(bus, &sink, &streams().await?).await?;
                }
            }
            2 if start => self.pause_speech(bus, worker.address, resume).await?,
            _ => {}
        }
        Ok(())
    }

    async fn pause_speech(
        &mut self,
        bus: &Connection,
        address: bluer::Address,
        resume: bool,
    ) -> Result<()> {
        // Ignore repeated starts, including after a manual Play or an inconclusive pause.
        if self
            .speech
            .as_ref()
            .is_some_and(|(when, _)| when.elapsed() < Duration::from_secs(60))
        {
            return Ok(());
        }
        self.cancel_resume();
        let now = Instant::now();
        self.speech = Some((now, None));
        let sink = Sink::find(address).await?;
        let paused = pause_routed(bus, &sink, &streams().await?).await?;
        if resume {
            self.speech = Some((now, paused));
        }
        Ok(())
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
        self.cancel_conversation();
        let sink = Sink::find(address).await?;
        skip_routed(bus, &sink, &streams().await?, press).await
    }
}
