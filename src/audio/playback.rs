use super::{LOST_END, SILENCE, Sink, pactl, remote_player};
use anyhow::Result;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use tokio::time::{Duration, Instant};
use zbus::{Connection, OwnedVariant, Proxy, Variant, fdo::DBusProxy};
pub struct Player {
    pub pid: u32,
    pub desktop: String,
}

const MPRIS: &str = "/org/mpris/MediaPlayer2";

// Some native PipeWire streams publish labels but no process identity.
fn matches_without_process(props: &Value, app: &str) -> bool {
    if !props["application.process.id"].is_null() {
        return false;
    }
    if let Some(id) = props["application.id"].as_str().filter(|id| !id.is_empty()) {
        return id.trim_end_matches(".desktop") == app;
    }
    let Some(name) = props["application.name"].as_str() else {
        return false;
    };
    props["application.icon_name"] == app
        && props["node.name"] == name
        && name.eq_ignore_ascii_case(app.rsplit_once('.').map_or(app, |(_, label)| label))
}

// Chromium plays audio from a child of the process that owns the MPRIS name.
// The shared process name excludes other apps launched by the player.
fn audio_helper(pid: u32, player: u32) -> bool {
    let read = |pid, file| std::fs::read_to_string(format!("/proc/{pid}/{file}")).ok();
    let parent = read(pid, "status").and_then(|status| {
        let id = status.lines().find_map(|line| line.strip_prefix("PPid:"))?;
        id.trim().parse().ok()
    });
    parent == Some(player)
        && read(pid, "comm").is_some_and(|name| Some(name) == read(player, "comm"))
}

fn process_id(props: &Value) -> Option<u32> {
    props["application.process.id"].as_str()?.parse().ok()
}

impl Player {
    fn desktop_id(&self) -> &str {
        self.desktop.trim_end_matches(".desktop")
    }

    pub(super) fn matches(&self, props: &Value, unique: bool) -> bool {
        if remote_player(&self.desktop) || super::remote_stream(props) {
            return false;
        }
        let app = self.desktop_id();
        let fallback = unique && !app.is_empty();
        // A sandbox PID may refer to a different process on the host.
        if let Some(id) = props["pipewire.access.portal.app_id"]
            .as_str()
            .filter(|id| !id.is_empty())
        {
            return fallback && id.trim_end_matches(".desktop") == app;
        }
        self.matches_native(props, fallback, app)
    }

    fn matches_native(&self, props: &Value, fallback: bool, app: &str) -> bool {
        if process_id(props).is_some_and(|pid| pid == self.pid || audio_helper(pid, self.pid)) {
            return true;
        }
        let Some(binary) = props["application.process.binary"].as_str() else {
            return fallback && matches_without_process(props, app);
        };
        fallback && (app == binary || app == format!("{binary}_{binary}"))
    }

    async fn lookup(bus: &Connection, dbus: &DBusProxy<'_>, owner: &str) -> Result<(Self, bool)> {
        let pid = dbus
            .get_connection_unix_process_id(owner.try_into()?)
            .await?;
        // A lazy GetAll would spend the DesktopEntry timeout on unrelated properties.
        let root = uncached_mpris(bus, owner, "org.mpris.MediaPlayer2").await?;
        let entry = root.get_property::<String>("DesktopEntry");
        let reply = tokio::time::timeout(Duration::from_millis(500), entry).await;
        let timed_out = reply.is_err();
        let desktop = reply.ok().and_then(Result::ok).unwrap_or_default();
        Ok((Self { pid, desktop }, timed_out))
    }
}

#[derive(Default)]
struct MediaOwner {
    applications: BTreeSet<String>,
    remote: bool,
    chromium: bool,
}

async fn media_owners(proxy: &DBusProxy<'_>) -> Result<BTreeMap<String, MediaOwner>> {
    let names = proxy.list_names().await?;
    let mut owners = BTreeMap::new();
    for name in &names {
        let Some(application) = name.strip_prefix("org.mpris.MediaPlayer2.") else {
            continue;
        };
        let owner = match proxy.get_name_owner(name.as_ref()).await {
            Ok(owner) => owner.to_string(),
            Err(zbus::fdo::Error::NameHasNoOwner(_)) => continue,
            Err(error) => return Err(error.into()),
        };
        let service = owners.entry(owner).or_insert_with(MediaOwner::default);
        // MPRIS 2.2 allows an extra instance to append one component to the
        // usual name. Keep both forms because the usual name can contain dots.
        service.applications.insert(application.to_owned());
        if let Some((base, _)) = application.rsplit_once('.') {
            service.applications.insert(base.to_owned());
        }
        service.remote |= remote_player(name.as_str());
        service.chromium |= name
            .strip_prefix("org.mpris.MediaPlayer2.chromium.instance")
            .is_some_and(|pid| pid.parse::<u32>().is_ok());
    }
    Ok(owners)
}

#[derive(Default)]
struct Players {
    local: BTreeMap<String, Player>,
    chromium: BTreeSet<String>,
}

async fn players(bus: &Connection) -> Result<Players> {
    let proxy = &DBusProxy::new(bus).await?;
    let mut players = Players::default();
    let services = media_owners(proxy).await?;
    let mut timed_out = BTreeSet::new();
    // Auto Pause checks the route twice in two seconds. Slow players must share
    // the wait for DesktopEntry on each pass.
    let local = services.iter().filter(|(_, service)| !service.remote);
    let lookups = local.map(|(owner, service)| async move {
        (owner, service, Player::lookup(bus, proxy, owner).await)
    });
    for (owner, service, result) in futures_util::future::join_all(lookups).await {
        let (player, timeout) = match result {
            Ok(player) => player,
            Err(_) if !proxy.name_has_owner(owner.as_str().try_into()?).await? => continue,
            Err(error) => return Err(error),
        };
        if service.chromium {
            players.chromium.insert(owner.clone());
        }
        if timeout {
            timed_out.extend(service.applications.iter().cloned());
        }
        players.local.insert(owner.clone(), player);
    }
    players.exclude_ambiguous_entries(&services, &timed_out);
    Ok(players)
}

impl Players {
    // A slow instance can share a DesktopEntry with a responsive one.
    // Keep PID matches and preserve the exclusion of remote players.
    fn exclude_ambiguous_entries(
        &mut self,
        services: &BTreeMap<String, MediaOwner>,
        timed_out: &BTreeSet<String>,
    ) {
        for (owner, player) in &mut self.local {
            if !services[owner].applications.is_disjoint(timed_out)
                && !remote_player(&player.desktop)
            {
                player.desktop.clear();
            }
        }
    }
}

pub async fn streams() -> Result<Vec<Value>> {
    let data = pactl(&["--format=json", "list", "sink-inputs"]).await?;
    let mut streams: Vec<Value> = serde_json::from_slice(&data)?;
    streams.retain(|stream| stream["properties"]["node.name"] != SILENCE);
    Ok(streams)
}

async fn transport<'a>(bus: &'a Connection, owner: &'a str) -> zbus::Result<Proxy<'a>> {
    // Pause can return before PlaybackStatus changes. Poll the player, not a cached value.
    uncached_mpris(bus, owner, "org.mpris.MediaPlayer2.Player").await
}

async fn uncached_mpris<'a>(
    bus: &'a Connection,
    owner: &'a str,
    interface: &'static str,
) -> zbus::Result<Proxy<'a>> {
    zbus::proxy::Builder::<Proxy<'_>>::new(bus)
        .destination(owner)
        .path(MPRIS)
        .interface(interface)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
}

fn owner_of(players: &BTreeMap<String, Player>, stream: &Value) -> Option<String> {
    let props = &stream["properties"];
    // A child with its own player takes precedence over its parent. Keep the
    // normal stream checks even for an exact PID because portal PIDs are local.
    let pid = process_id(props);
    enum Match {
        Exact,
        Native,
        Application,
    }
    for by in [Match::Exact, Match::Native, Match::Application] {
        let mut matched = players.iter().filter(|(_, player)| match by {
            Match::Exact => Some(player.pid) == pid && player.matches(props, false),
            Match::Native => player.matches(props, false),
            Match::Application => player.matches(props, true),
        });
        if let Some((owner, _)) = matched.next() {
            return matched.next().is_none().then(|| owner.clone());
        }
    }
    None
}

fn routed_owner(
    players: &BTreeMap<String, Player>,
    streams: &[Value],
    stream: &Value,
) -> Option<String> {
    let owner = owner_of(players, stream)?;
    let player = &players[&owner];
    for other in streams {
        if other["corked"] != false || other["sink"] == stream["sink"] {
            continue;
        }
        if !player.matches(&other["properties"], true) {
            continue;
        }
        // Only distinct native PIDs can disambiguate a match across outputs.
        if !player.matches(&stream["properties"], false) || owner_of(players, other)? == owner {
            return None;
        }
    }
    Some(owner)
}

fn single_stream<'a>(sink: &Sink, streams: &'a [Value]) -> Option<(&'a Value, u64)> {
    let inputs = sink.active_inputs(streams)?;
    let [stream] = inputs.as_slice() else {
        return None;
    };
    Some((stream, stream["index"].as_u64()?))
}

struct Playing {
    owner: String,
    stream: u64,
    properties: Proxy<'static>,
    changes: zbus::proxy::SignalStream<'static>,
}

impl Playing {
    async fn observe(bus: &Connection, sink: &Sink, streams: &[Value]) -> Result<Option<Self>> {
        let Some((input, stream)) = single_stream(sink, streams) else {
            return Ok(None);
        };
        if super::remote_stream(&input["properties"]) {
            return Ok(None);
        }
        let players = players(bus).await?;
        let Some(owner) = routed_owner(&players.local, streams, input) else {
            return Ok(None);
        };
        let properties = Proxy::new_owned(
            bus.clone(),
            owner.clone(),
            MPRIS,
            "org.freedesktop.DBus.Properties",
        )
        .await?;
        let changes = properties
            .receive_signal_with_args("PropertiesChanged", &[(0, "org.mpris.MediaPlayer2.Player")])
            .await?;
        let proxy = transport(bus, &owner).await?;
        let status = proxy.get_property::<String>("PlaybackStatus").await?;
        Ok((status == "Playing").then_some(Self {
            owner,
            stream,
            properties,
            changes,
        }))
    }

    fn matching_stream<'a>(
        &self,
        sink: &Sink,
        players: &Players,
        inputs: &'a [Value],
    ) -> Option<&'a Value> {
        let (input, index) = single_stream(sink, inputs)?;
        if index != self.stream || routed_owner(&players.local, inputs, input)? != self.owner {
            return None;
        }
        Some(input)
    }
}

// MPRIS can take long enough for the player to move to another output.
// Recheck the selected pair and its streams after the last status reply.
async fn current_route(
    bus: &Connection,
    address: bluer::Address,
    sink: &Sink,
) -> Result<(Players, Vec<Value>)> {
    let players = players(bus).await?;
    let current = Sink::find(address).await?;
    if current.index != sink.index || current.name != sink.name {
        return Ok((players, Vec::new()));
    }
    Ok((players, streams().await?))
}

fn skip_candidates(
    active: Vec<&Value>,
    streams: &[Value],
    players: &BTreeMap<String, Player>,
) -> BTreeSet<String> {
    active
        .into_iter()
        .filter_map(|stream| routed_owner(players, streams, stream))
        .collect()
}

// A notification may overlap a player. Stem presses need a unique player, whereas
// automatic pause and later resume also need a unique stream.
async fn skip_target(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
    address: Option<bluer::Address>,
) -> Result<Option<String>> {
    let active = sink.active_inputs(streams).unwrap_or_default();
    if active
        .iter()
        .all(|stream| super::remote_stream(&stream["properties"]))
    {
        return Ok(None);
    }
    let players = players(bus).await?;
    let mut target = None;
    let candidates = skip_candidates(active, streams, &players.local);
    for owner in &candidates {
        let status: String = transport(bus, owner)
            .await?
            .get_property("PlaybackStatus")
            .await?;
        if status == "Playing" && target.replace(owner.clone()).is_some() {
            return Ok(None);
        }
    }
    let (Some(address), Some(owner)) = (address, &target) else {
        return Ok(target);
    };
    let (players, inputs) = current_route(bus, address, sink).await?;
    let active = sink.active_inputs(&inputs).unwrap_or_default();
    let current = skip_candidates(active, &inputs, &players.local);
    // Newly routed players haven't had their playback status checked.
    if !current.contains(owner) || !current.is_subset(&candidates) {
        return Ok(None);
    }
    Ok(target)
}

/// Dispatch a stem press using the caller's routing snapshot.
pub async fn skip_routed(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
    press: crate::Press,
) -> Result<()> {
    let target = skip_target(bus, sink, streams, None).await?;
    send_skip(bus, target, press).await
}

async fn send_skip(bus: &Connection, target: Option<String>, press: crate::Press) -> Result<()> {
    if let Some(owner) = target {
        let method = match press {
            crate::Press::Single => "Pause",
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

// Next and Previous can change the track while the player stays Paused.
// Some players omit track IDs. Keep the existing stream checks for those players.
async fn track_id(player: &Proxy<'_>) -> Result<Option<OwnedVariant>> {
    let get = player.get_property::<BTreeMap<String, OwnedVariant>>("Metadata");
    let mut metadata = tokio::time::timeout(Duration::from_millis(500), get).await??;
    match metadata.remove("mpris:trackid") {
        None => Ok(None),
        Some(id) if matches!(*id, Variant::ObjectPath(_) | Variant::Str(_)) => Ok(Some(id)),
        Some(_) => anyhow::bail!("Invalid MPRIS track ID"),
    }
}

fn track_changed(
    track: Option<&Variant<'_>>,
    metadata: Option<&Variant<'_>>,
    invalidated: &[&str],
) -> bool {
    if invalidated.contains(&"Metadata") {
        return true;
    }
    match metadata {
        None => false,
        Some(Variant::Dict(values)) => {
            values.get::<_, &Variant>(&"mpris:trackid").ok() != Some(track)
        }
        _ => true,
    }
}

fn interrupted(
    message: &zbus::Message,
    awaiting_pause: Option<&mut bool>,
    track: Option<&Variant<'_>>,
) -> bool {
    let body = message.body();
    let Ok((_, changed, invalidated)) =
        body.deserialize::<(&str, BTreeMap<&str, Variant>, Vec<&str>)>()
    else {
        return true;
    };
    if awaiting_pause.is_some() && track_changed(track, changed.get("Metadata"), &invalidated) {
        return true;
    }
    if invalidated.contains(&"PlaybackStatus") {
        // Only the first invalidation can be our own Pause, verified by the later Get.
        return !awaiting_pause.is_some_and(std::mem::take);
    }
    match (changed.get("PlaybackStatus"), awaiting_pause) {
        (None, _) => false,
        (Some(Variant::Str(value)), Some(awaiting_pause)) if value.as_str() == "Paused" => {
            *awaiting_pause = false;
            false
        }
        _ => true,
    }
}

// A status change during the output check invalidates the Playing snapshot.
// Another status query here would open the same window for a route change.
fn playback_changed(changes: &mut zbus::proxy::SignalStream<'_>) -> bool {
    use futures_util::{FutureExt, StreamExt};
    while let Some(change) = changes.next().now_or_never() {
        if change.is_none_or(|message| interrupted(&message, None, None)) {
            return true;
        }
    }
    false
}

async fn confirm_pause(properties: &Proxy<'_>) -> Result<zbus::message::Sequence> {
    let args = ("org.mpris.MediaPlayer2.Player", "PlaybackStatus");
    loop {
        let reply = properties.call_method("Get", &args).await?;
        if matches!(reply.body().deserialize::<zbus::Variant>()?, zbus::Variant::Str(s) if s.as_str() == "Paused")
        {
            return Ok(reply.recv_position());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn monitor_pause(
    mut changes: zbus::proxy::SignalStream<'static>,
    confirmed: zbus::message::Sequence,
    track: Option<OwnedVariant>,
) -> tokio::task::JoinHandle<()> {
    use futures_util::StreamExt;
    tokio::spawn(async move {
        // Use bus order even when the monitor starts after signals have queued.
        let mut awaiting_pause = true;
        while let Some(message) = changes.next().await {
            awaiting_pause &= message.recv_position() < confirmed;
            if interrupted(&message, Some(&mut awaiting_pause), track.as_deref()) {
                break;
            }
        }
    })
}

pub struct Paused {
    monitor: tokio::task::JoinHandle<()>,
    owner: String,
    track: Option<OwnedVariant>,
    output: String,
    index: u64,
    stream: u64,
    expires: Instant,
}

impl Drop for Paused {
    fn drop(&mut self) {
        self.monitor.abort();
    }
}

enum ResumeTrigger {
    Reinsertion,
    Conversation,
}

impl Paused {
    fn active(&self) -> bool {
        !self.monitor.is_finished() && Instant::now() < self.expires
    }

    pub fn matches(&self, sink: &Sink, streams: &[Value]) -> bool {
        self.paused_stream(sink, streams, false).is_some()
    }

    fn paused_stream<'a>(
        &self,
        sink: &Sink,
        streams: &'a [Value],
        chromium: bool,
    ) -> Option<&'a Value> {
        if !self.active() || (&self.output, self.index) != (&sink.name, sink.index) {
            return None;
        }
        let stream = self.original_input(streams)?;
        (stream["corked"].as_bool()? || chromium).then_some(stream)
    }

    // The original input must be present exactly once. Every other input must be idle.
    fn original_input<'a>(&self, streams: &'a [Value]) -> Option<&'a Value> {
        let mut candidates = streams
            .iter()
            .filter(|s| s["index"] == self.stream || s["corked"] != true);
        let stream = candidates.next()?;
        if candidates.next().is_some() {
            return None;
        }
        (stream["index"] == self.stream && stream["sink"] == self.index).then_some(stream)
    }

    pub async fn resume(self, bus: &Connection, sink: &Sink, streams: &[Value]) -> Result<()> {
        self.resume_with(bus, ResumeTrigger::Reinsertion, async {
            Ok((sink.clone(), streams.to_vec()))
        })
        .await
        .map(drop)
    }

    async fn resume_on(
        &self,
        bus: &Connection,
        address: bluer::Address,
        trigger: ResumeTrigger,
    ) -> Result<bool> {
        self.resume_with(bus, trigger, async {
            Ok((Sink::find(address).await?, streams().await?))
        })
        .await
    }

    // Returns whether the ticket is used up. Only a blocked output leaves it usable.
    async fn resume_with(
        &self,
        bus: &Connection,
        trigger: ResumeTrigger,
        route: impl Future<Output = Result<(Sink, Vec<Value>)>>,
    ) -> Result<bool> {
        if !self.active() {
            return Ok(true);
        }
        let owners = media_owners(&DBusProxy::new(bus).await?).await?;
        if owners.get(&self.owner).is_none_or(|owner| owner.remote) {
            return Ok(true);
        }
        let proxy = transport(bus, &self.owner).await?;
        if proxy.get_property::<String>("PlaybackStatus").await? != "Paused"
            || track_id(&proxy).await? != self.track
        {
            return Ok(true);
        }
        // Players can withdraw or appear while status and metadata are in flight.
        let players = players(bus).await?;
        // Chromium can feed silence for ten seconds after reporting Paused.
        let chromium =
            matches!(trigger, ResumeTrigger::Reinsertion) && players.chromium.contains(&self.owner);
        // The paused input may move while the MPRIS calls are in flight.
        let (sink, streams) = route.await?;
        if let Some(stream) = self.paused_stream(&sink, &streams, chromium)
            && owner_of(&players.local, stream).as_ref() == Some(&self.owner)
        {
            proxy.call_noreply("Play", &()).await?;
            return Ok(true);
        }
        Ok(false)
    }
}

/// Pause a single playing stream using the caller's routing snapshot.
pub async fn pause_routed(
    bus: &Connection,
    sink: &Sink,
    streams: &[Value],
) -> Result<Option<Paused>> {
    let Some(playing) = Playing::observe(bus, sink, streams).await? else {
        return Ok(None);
    };
    let Some(playing) = confirm_playing(bus, playing, sink, None).await? else {
        return Ok(None);
    };
    pause_confirmed(bus, playing, sink).await
}

async fn pause_on(
    bus: &Connection,
    address: bluer::Address,
    recent: &mut Option<(u8, Paused)>,
) -> Result<Option<Paused>> {
    let sink = Sink::find(address).await?;
    let streams = streams().await?;
    let Some(playing) = Playing::observe(bus, &sink, &streams).await? else {
        return Ok(None);
    };
    // The paused player has started again, so its ticket is over. Drop it before the next
    // checks, because the user can pause by hand while they run.
    recent.take_if(|(_, ticket)| ticket.owner == playing.owner);
    let Some(playing) = confirm_playing(bus, playing, &sink, Some(address)).await? else {
        return Ok(None);
    };
    // From here an earlier ticket could resume a player other than the one paused now.
    *recent = None;
    pause_confirmed(bus, playing, &sink).await
}

pub(super) async fn confirmed_profile_app(
    bus: &Connection,
    address: bluer::Address,
    sink: &Sink,
    streams: &[Value],
) -> Result<Option<String>> {
    let Some(mut playing) = Playing::observe(bus, sink, streams).await? else {
        return Ok(None);
    };
    let (players, inputs) = current_route(bus, address, sink).await?;
    if playback_changed(&mut playing.changes) {
        return Ok(None);
    }
    let inputs = sink.profile_streams(inputs);
    let Some(input) = playing.matching_stream(sink, &players, &inputs) else {
        return Ok(None);
    };
    let props = &input["properties"];
    if super::has_process_identity(props) {
        return Ok(None);
    }
    Ok(props["application.icon_name"].as_str().map(str::to_owned))
}

async fn confirm_playing(
    bus: &Connection,
    mut playing: Playing,
    sink: &Sink,
    address: Option<bluer::Address>,
) -> Result<Option<Playing>> {
    // A stale first status reply must not give us permission to resume.
    let player = transport(bus, &playing.owner).await?;
    if player.get_property::<String>("PlaybackStatus").await? != "Playing" {
        return Ok(None);
    }
    if let Some(address) = address {
        let (players, inputs) = current_route(bus, address, sink).await?;
        if playing.matching_stream(sink, &players, &inputs).is_none() {
            return Ok(None);
        }
    }
    if playback_changed(&mut playing.changes) {
        return Ok(None);
    }
    Ok(Some(playing))
}

async fn pause_confirmed(
    bus: &Connection,
    playing: Playing,
    sink: &Sink,
) -> Result<Option<Paused>> {
    let player = transport(bus, &playing.owner).await?;
    let expires = Instant::now() + Duration::from_secs(30);
    // Start the identity read before Pause, without delaying Pause for its reply.
    // If metadata cannot be read, leave the player paused without a resume ticket.
    let (track, pause) = tokio::join!(
        biased;
        track_id(&player),
        player.call::<_, _, ()>("Pause", &()),
    );
    pause?;
    let Ok(track) = track else {
        return Ok(None);
    };
    let Ok(confirmed) = tokio::time::timeout(
        Duration::from_millis(500),
        confirm_pause(&playing.properties),
    )
    .await
    else {
        return Ok(None);
    };
    Ok(Some(Paused {
        monitor: monitor_pause(playing.changes, confirmed?, track.clone()),
        track,
        owner: playing.owner,
        output: sink.name.clone(),
        index: sink.index,
        stream: playing.stream,
        expires,
    }))
}

struct Interrupted {
    /// The AirPods in ear when the channel closed.
    worn: u8,
    ended: Option<bool>,
}

#[derive(Default)]
pub struct Playback {
    recent: Option<(u8, Paused)>,
    /// `recent` has had its one attempt with the other AirPod in the case.
    tried_in_case: bool,
    speech: Option<(Instant, Option<Paused>)>,
    /// Only this Bluetooth connection and selection can continue a missed fade.
    volume_speech: Option<bluer::Address>,
    /// The control channel closed during `speech`, so its end may never be reported.
    interrupted: Option<Interrupted>,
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
    Removed {
        before: u8,
        resume: bool,
    },
    /// `in_case`: the other AirPod is in the case.
    Reinserted {
        worn: u8,
        in_case: bool,
    },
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
            std::cmp::Ordering::Less if resume => Some(Self::Reinserted {
                worn: after,
                in_case: false,
            }),
            _ => None,
        }
    }
}

impl Playback {
    pub fn cancel_resume(&mut self) {
        self.recent = None
    }

    pub fn cancel_conversation(&mut self) {
        self.cancel_speech_pause();
        self.volume_speech = None;
    }

    fn cancel_speech_pause(&mut self) {
        self.speech = None;
        self.interrupted = None;
    }

    pub fn start_conversation(
        &self,
        address: bluer::Address,
        previous: Option<tokio::task::JoinHandle<Option<super::Pending>>>,
    ) -> super::Conversation {
        super::Conversation::spawn(address, previous, self.volume_speech == Some(address))
    }

    pub fn interrupt_conversation(&mut self, worn: Option<u8>) {
        if self.speech.is_some() {
            let interrupted = self.interrupted.get_or_insert(Interrupted {
                worn: worn.unwrap_or(0),
                ended: None,
            });
            // Another channel can close before wear arrives. Ongoing speech may
            // lose its end on that channel, but a reported end still counts.
            if interrupted.ended == Some(false) {
                interrupted.ended = None;
            }
        }
    }

    /// The next channel can report speech before the model and before wear.
    pub fn interrupted_speech(&mut self, status: u8) {
        let Some(interrupted) = &mut self.interrupted else {
            return;
        };
        match status {
            1..=3 => interrupted.ended = Some(false),
            4 | 6 | 7 => interrupted.ended = Some(true),
            8 | 9 => self.cancel_conversation(),
            _ => {}
        }
    }

    /// The first wear report of the next channel decides what interrupted speech becomes.
    /// Returns whether it has ended.
    pub fn settle_interrupted(&mut self, worn: u8, policy: PausePolicy) -> bool {
        let Some(interrupted) = self.interrupted.take() else {
            return false;
        };
        let removal = Wear::with_policy(Some(interrupted.worn), Some(worn), policy);
        if let Some(Wear::Removed { before, resume }) = removal {
            self.await_reinsertion(before, resume);
        }
        match interrupted.ended {
            Some(true) => self.extend_speech_ticket(),
            Some(false) => return false,
            None => {}
        }
        worn > 0
    }

    /// A player that speech already paused now waits for the AirPod instead.
    /// Keep the time of the speech, so that a repeated start cannot pause again.
    fn await_reinsertion(&mut self, before: u8, resume: bool) {
        let paused = self.speech.as_mut().and_then(|(_, ticket)| ticket.take());
        if let Some(ticket) = paused.filter(|_| resume) {
            self.recent = Some((before, ticket));
            self.tried_in_case = false;
        }
    }

    pub async fn end_speech(
        &mut self,
        bus: &Connection,
        address: bluer::Address,
        resume: bool,
    ) -> Result<()> {
        if let Some((_, Some(ticket))) = self.speech.take()
            && resume
        {
            ticket
                .resume_on(bus, address, ResumeTrigger::Conversation)
                .await?;
        }
        Ok(())
    }

    /// Only a reported end can resume after a long conversation.
    fn extend_speech_ticket(&mut self) {
        if let Some((last, Some(ticket))) = &mut self.speech {
            ticket.expires = *last + LOST_END;
        }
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
        match (mode, limit, start) {
            (0 | 1, 100, _) => self.volume_speech = None,
            (0 | 1, _, true) => self.volume_speech = Some(worker.address),
            _ => {}
        }
        match mode {
            0 => worker.limit(limit, start).await,
            1 => worker.relative(limit, start).await,
            // The first wear report tells whether the AirPods are still worn.
            2 if limit == 100 && self.interrupted.is_some() => {}
            2 if limit == 100 => {
                self.extend_speech_ticket();
                self.end_speech(bus, worker.address, resume).await?
            }
            2 => self.pause_speech(bus, worker.address, speech).await?,
            _ => {}
        }
        Ok(())
    }

    /// Only ongoing speech can refresh the five-minute wait for a reported end.
    pub fn continue_speech(&mut self, now: Instant) -> bool {
        if let Some((last, _)) = &mut self.speech
            && now.duration_since(*last) < LOST_END
        {
            *last = now;
            return true;
        }
        false
    }

    async fn pause_speech(
        &mut self,
        bus: &Connection,
        address: bluer::Address,
        speech: Speech,
    ) -> Result<()> {
        let now = Instant::now();
        if self.continue_speech(now) || !speech.start {
            return Ok(());
        }
        // An interrupted lookup must not suppress the next speech start.
        self.cancel_conversation();
        let paused = pause_on(bus, address, &mut self.recent).await?;
        self.speech = Some((now, if speech.resume { paused } else { None }));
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
                self.await_reinsertion(before, resume);
                if let Some(ticket) = pause_on(bus, address, &mut self.recent).await? {
                    self.recent = resume.then_some((before, ticket));
                    self.tried_in_case = false;
                }
            }
            Wear::Reinserted { worn, in_case } => {
                let Some((count, _)) = &self.recent else {
                    return Ok(());
                };
                if worn >= *count {
                    return self.resume_worn(bus, address).await;
                }
                if in_case {
                    self.resume_in_case(bus, address).await?;
                }
            }
        }
        Ok(())
    }

    // As many AirPods are in ear as before the pause. The ticket ends even if a check fails.
    async fn resume_worn(&mut self, bus: &Connection, address: bluer::Address) -> Result<()> {
        if let Some((_, ticket)) = self.recent.take() {
            ticket
                .resume_on(bus, address, ResumeTrigger::Reinsertion)
                .await?;
        }
        Ok(())
    }

    // The AirPod in the case can still return to the ear. Keep the ticket for that if the
    // output blocks this attempt, for example before the player stops its stream.
    // Reports repeat after a refresh, a role swap or a lid change, so only the first one counts.
    async fn resume_in_case(&mut self, bus: &Connection, address: bluer::Address) -> Result<()> {
        if std::mem::replace(&mut self.tried_in_case, true) {
            return Ok(());
        }
        if let Some((count, ticket)) = self.recent.take()
            && !ticket
                .resume_on(bus, address, ResumeTrigger::Reinsertion)
                .await?
        {
            self.recent = Some((count, ticket));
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
        self.cancel_speech_pause();
        let sink = Sink::find(address).await?;
        let target = skip_target(bus, &sink, &streams().await?, Some(address)).await?;
        send_skip(bus, target, press).await
    }
}

#[cfg(test)]
#[path = "../../tests/common/speech_window.rs"]
mod speech_window;

#[cfg(test)]
#[path = "../../tests/common/ownership.rs"]
mod ownership;
