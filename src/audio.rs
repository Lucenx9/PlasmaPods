use anyhow::{Context, Result, ensure};
use serde_json::Value;

use tokio::{
    process::Command,
    time::{Duration, timeout},
};

const AUDIO_UNAVAILABLE: &str = "Audio output unavailable";

// A name is a routing hint from the client, never an access check. Require
// positive evidence that every active reader of this source wants dictation.
fn dictation_only(readers: &[Value], index: u64) -> bool {
    let mut found = false;
    for reader in readers {
        if reader["source"] != index || reader["corked"] == true {
            continue;
        }
        if reader["corked"] != false
            || !matches!(
                reader["properties"]["node.name"].as_str(),
                Some("superwhisper-capture" | "superwhisper-history")
            )
        {
            return false;
        }
        found = true;
    }
    found
}

pub async fn dictation_recorder(instance: &str) -> bool {
    timeout(Duration::from_millis(100), async {
        let data = pactl(&["--format=json", "list", "sources"]).await?;
        let sources: Vec<Value> = serde_json::from_slice(&data)?;
        let index = sources
            .iter()
            .find(|source| source["properties"]["plasmapods.dictation"] == instance)
            .and_then(|source| source["index"].as_u64())
            .context("No dictation source")?;
        // The PipeWire running transition can precede Pulse's reader list.
        // Wait only for an empty list. A known other app takes HD immediately.
        loop {
            let data = pactl(&["--format=json", "list", "source-outputs"]).await?;
            let readers: Vec<Value> = serde_json::from_slice(&data)?;
            if readers
                .iter()
                .any(|r| r["source"] == index && r["corked"] != true)
            {
                return Ok::<_, anyhow::Error>(dictation_only(&readers, index));
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .is_ok_and(|result| result.unwrap_or(false))
}

#[test]
fn dictation_requires_only_recognized_running_readers_on_this_input() {
    use serde_json::json;
    let reader = |name: &str| json!({"source":43, "corked":false,"properties":{"node.name":name}});
    let capture = reader("superwhisper-capture");
    let history = reader("superwhisper-history");
    let other = reader("ordinary-recorder");
    let mut paused = other.clone();
    paused["corked"] = true.into();
    assert!(!dictation_only(&[], 43));
    assert!(!dictation_only(std::slice::from_ref(&capture), 44));
    assert!(!dictation_only(&[capture.clone(), other], 43));
    assert!(!dictation_only(&[reader("other-superwhisper-capture")], 43));
    assert!(!dictation_only(
        &[capture.clone(), json!({"source":43})],
        43
    ));
    assert!(dictation_only(&[capture, history, paused], 43));
}

// WirePlumber can remember the default by node name across connections.
// Keep sources without routing permission out of this group.
pub const HD_AUTO: &str = "PlasmaPods_HD_Auto";

/// The source can reach PipeWire Pulse a little after pw-cat becomes ready.
/// Only one write is allowed. A later manual choice must win.
pub async fn prefer_hd_input(instance: &str) -> Result<()> {
    let index = timeout(Duration::from_secs(2), async {
        loop {
            let data = pactl(&["--format=json", "list", "sources"]).await?;
            let sources: Vec<Value> = serde_json::from_slice(&data)?;
            if let Some(source) = sources.iter().find(|source| {
                source["name"] == HD_AUTO && source["properties"]["plasmapods.instance"] == instance
            }) {
                return source["index"].as_u64().context("Missing source index");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await??;
    pactl(&["set-default-source", &index.to_string()]).await?;
    // WirePlumber applies the configured default in a later rescan.
    timeout(Duration::from_secs(2), async {
        while !hd_input_selected().await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .context("Default input not confirmed")?;
    Ok(())
}

pub async fn hd_input_selected() -> bool {
    pactl(&["get-default-source"])
        .await
        .is_ok_and(|name| name.trim_ascii() == HD_AUTO.as_bytes())
}

async fn pactl(args: &[&str]) -> Result<Vec<u8>> {
    let out = timeout(
        Duration::from_secs(2),
        Command::new("pactl").args(args).kill_on_drop(true).output(),
    )
    .await
    .context(AUDIO_UNAVAILABLE)?
    .context(AUDIO_UNAVAILABLE)?;
    ensure!(out.status.success(), AUDIO_UNAVAILABLE);
    Ok(out.stdout)
}

pub async fn headset_loopback(address: bluer::Address) -> Result<bool> {
    let data = pactl(&["--format=json", "list", "sources"]).await?;
    let sources: Vec<Value> = serde_json::from_slice(&data)?;
    Ok(has_loopback(&sources, &address.to_string()))
}

/// A pair's stereo output, unless it is already suspended.
pub async fn open_stereo_output(address: bluer::Address) -> Result<Option<u64>> {
    // No other query may follow: the output could be suspended meanwhile.
    let (sink, _) = read_output(|| Sink::lookup(address), |_| true).await?;
    Ok(sink
        .filter(|s| s.stereo_a2dp && s.playback != "suspended")
        .map(|s| s.index))
}

/// Restart an output's A2DP stream. The output stays in place, unlike with a
/// card profile change.
pub async fn reopen_output(index: u64) -> Result<()> {
    let index = index.to_string();
    let suspended = pactl(&["suspend-sink", &index, "1"]).await;
    // PipeWire resumes an output in use by itself and ignores this request.
    // PulseAudio needs it, even if the reply to the first one was lost.
    pactl(&["suspend-sink", &index, "0"]).await?;
    suspended.map(drop)
}

// PlasmaPods' own stream never counts as an app that plays or picks a profile.
const SILENCE: &str = "PlasmaPods_Silence";

/// Play silence to a pair's stereo output, so that it does not suspend, until
/// dropped. Returns only on failure, including the loss of that output.
pub async fn keep_stereo_awake(address: bluer::Address) -> Result<()> {
    let (sink, _) = read_output(|| Sink::lookup(address), |_| true).await?;
    let sink = sink
        .filter(|s| s.stereo_a2dp)
        .context("AirPods output unavailable")?;
    // The name could already belong to the headset profile. The index is
    // PipeWire's serial for this one output. Never follow the default output,
    // and keep this stream out of the settings saved for music players.
    let mut player = Command::new("pw-cat")
        .args(["-p", "--raw", "--format=s16", "--channels=1"])
        .arg(format!("--target={}", sink.index))
        .arg("-P")
        .arg(format!(
            "{{ node.name = {SILENCE} application.name = PlasmaPods media.name = \"HD microphone\"
              node.dont-reconnect = true node.dont-fallback = true node.dont-move = true
              state.restore-props = false state.restore-target = false }}"
        ))
        .arg("-")
        // These override the target and properties given above.
        .env_remove("PIPEWIRE_NODE")
        .env_remove("PIPEWIRE_PROPS")
        .env_remove("PIPEWIRE_AUTOCONNECT")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("pw-cat unavailable")?;
    let mut input = player.stdin.take().context("No input for pw-cat")?;
    tokio::io::copy(&mut tokio::io::repeat(0), &mut input)
        .await
        .context("Silent playback ended")?;
    Ok(())
}

fn has_loopback(sources: &[Value], address: &str) -> bool {
    sources.iter().any(|source| {
        let props = &source["properties"];
        if props["bluez5.loopback"] != "true" {
            return false;
        }
        if let Some(id) = props.get("api.bluez5.address") {
            return id
                .as_str()
                .is_some_and(|id| id.eq_ignore_ascii_case(address));
        }
        // Some WirePlumber builds set the address only on the card. The
        // loopback is named bluez_input.<address>, sanitized by Pulse.
        let name = props.get("node.name").unwrap_or(&source["name"]);
        name.as_str()
            .and_then(|name| name.strip_prefix("bluez_input."))
            .is_some_and(|id| id.replace('_', ":").eq_ignore_ascii_case(address))
    })
}

#[test]
fn only_the_selected_wireplumber_loopback_needs_protection() {
    let sources = [
        serde_json::json!({"properties": {"api.bluez5.address": "AA:11:22:33:44:55"}}),
        serde_json::json!({"properties": {
            "api.bluez5.address": "AA:11:22:33:44:66", "bluez5.loopback": "true"
        }}),
    ];
    assert!(!has_loopback(&sources, "AA:11:22:33:44:55"));
    assert!(has_loopback(&sources, "aa:11:22:33:44:66"));
    let mut legacy = serde_json::json!({
        "name":"bluez_input.aa_11_22_33_44_55", "properties":{"bluez5.loopback":"true"}
    });
    let selected = "AA:11:22:33:44:55";
    assert!(has_loopback(std::slice::from_ref(&legacy), selected));
    assert!(!has_loopback(
        std::slice::from_ref(&legacy),
        "AA:11:22:33:44:66"
    ));
    legacy["properties"]["api.bluez5.address"] = "AA:11:22:33:44:66".into();
    assert!(!has_loopback(&[legacy], selected));
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sink {
    name: String,
    index: u64,
    pub volume: u8,
    raw: Option<[u32; 2]>,
    channel_map: Option<String>,
    pub codec: String,
    pub stereo_a2dp: bool,
    pub playback: &'static str,
    pub muted: bool,
    pub default_output: Option<bool>,
}

// pactl accepts positional volumes. JSON object order need not match the output.
// Equal levels (including mono) can still use a single argument without a map.
fn output_levels(
    channels: &serde_json::Map<String, Value>,
    channel_map: Option<&str>,
    peak: u64,
) -> Option<[u32; 2]> {
    let peak = u32::try_from(peak).ok()?;
    if channels.values().all(|c| c["value"] == peak) {
        return Some([peak; 2]);
    }
    let (first, second) = channel_map?.split_once(',')?;
    if channels.len() != 2 || first == second {
        return None;
    }
    let level = |name: &str| channels.get(name)?["value"].as_u64().map(|n| n as u32);
    Some([level(first)?, level(second)?])
}

// Move the louder channel to `peak` and keep the left/right ratio.
fn scaled(levels: [u32; 2], peak: u32) -> [u32; 2] {
    let loudest = levels[0].max(levels[1]).max(1);
    levels.map(|level| (u64::from(level) * u64::from(peak) / u64::from(loudest)) as u32)
}

impl Sink {
    // An error says nothing about the output. Only None means it is missing.
    async fn lookup(address: bluer::Address) -> Result<Option<Self>> {
        let data = pactl(&["--format=json", "list", "sinks"]).await?;
        let list: Vec<Value> = serde_json::from_slice(&data).context(AUDIO_UNAVAILABLE)?;
        Ok(Self::select(&list, &address.to_string()))
    }
    pub async fn find(address: bluer::Address) -> Result<Self> {
        Self::lookup(address)
            .await?
            .context("AirPods output unavailable")
    }
    pub async fn monitored(address: bluer::Address) -> Result<Option<Self>> {
        let mut sink = Self::lookup(address).await?;
        if let Some(sink) = &mut sink
            && let Ok(name) = pactl(&["get-default-sink"]).await
        {
            sink.default_output = Some(name.trim_ascii() == sink.name.as_bytes());
        }
        Ok(sink)
    }
    pub fn select(list: &[Value], address: &str) -> Option<Self> {
        let id = address.replace(':', "_").to_ascii_uppercase();
        let mut matching = list.iter().filter(|x| {
            x["name"].as_str().is_some_and(|name| {
                (name.starts_with("bluez_output.") || name.starts_with("bluez_sink."))
                    && name
                        .split('.')
                        .nth(1)
                        .is_some_and(|mac| mac.eq_ignore_ascii_case(&id))
            })
        });
        let sink = matching.next()?;
        if matching.next().is_some() {
            return None;
        }
        let channels = sink["volume"].as_object()?;
        let channel_map = sink["channel_map"].as_str();
        let peak = channels
            .values()
            .filter_map(|c| c["value"].as_u64())
            .max()?;
        let volume = (peak.min(65536) * 100 + 32768) / 65536;
        let props = &sink["properties"];
        Some(Self {
            playback: match sink["state"].as_str() {
                Some("RUNNING") => "running",
                Some("IDLE") => "idle",
                Some("SUSPENDED") => "suspended",
                _ => "unknown",
            },
            stereo_a2dp: channels.len() == 2
                && ["api.bluez5.profile", "bluetooth.protocol"]
                    .iter()
                    .filter_map(|key| props[*key].as_str())
                    .any(|profile| matches!(profile, "a2dp-sink" | "a2dp_sink")),
            raw: output_levels(channels, channel_map, peak),
            channel_map: channel_map.map(str::to_owned),
            index: sink["index"].as_u64()?,
            name: sink["name"].as_str()?.into(),
            volume: volume.min(100) as u8,
            default_output: None,
            muted: sink["mute"].as_bool()?,
            codec: props["api.bluez5.codec"]
                .as_str()
                .or_else(|| props["bluetooth.codec"].as_str())
                .unwrap_or_default()
                .to_uppercase(),
        })
    }
    async fn set_levels(&self, levels: [u32; 2]) -> Result<()> {
        if self.raw != Some(levels) {
            let index = self.index.to_string();
            let [first, second] = levels.map(|level| level.to_string());
            let args = ["set-sink-volume", &index, &first, &second];
            pactl(if first == second { &args[..3] } else { &args }).await?;
        }
        Ok(())
    }
    pub async fn set(&self, key: &str, n: u8) -> Result<()> {
        match key {
            "volume" if n <= 100 => match self.raw {
                // One percentage would reset a manual balance on both channels.
                Some([left, right]) if left != right => {
                    let peak = u32::from(n) * 65536 / 100;
                    return self.set_levels(scaled([left, right], peak)).await;
                }
                // The same name can already belong to the headset profile.
                _ => {
                    let index = self.index.to_string();
                    pactl(&["set-sink-volume", &index, &format!("{n}%")]).await?
                }
            },
            "output" if n == 1 => pactl(&["set-default-sink", &self.name]).await?,
            "mute" if n <= 1 => pactl(&["set-sink-mute", &self.name, &n.to_string()]).await?,
            _ => anyhow::bail!("Invalid audio value"),
        };
        Ok(())
    }
    fn active_inputs<'a>(&self, streams: &'a [Value]) -> Option<Vec<&'a Value>> {
        let mut inputs = Vec::new();
        for stream in streams {
            if stream["sink"].as_u64()? == self.index && !stream["corked"].as_bool()? {
                inputs.push(stream);
            }
        }
        Some(inputs)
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

fn remote_player(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["kdeconnect", "playerctld", "mpris-proxy", "mpris2proxy"]
        .iter()
        .any(|proxy| name.contains(proxy))
}

const APP_KEYS: [&str; 3] = [
    "pipewire.access.portal.app_id",
    "application.id",
    "application.process.binary",
];

fn remote_stream(props: &Value) -> bool {
    APP_KEYS
        .into_iter()
        .any(|key| props[key].as_str().is_some_and(remote_player))
}

fn app_id(props: &Value) -> Option<&str> {
    let mut ids = APP_KEYS
        .into_iter()
        .filter_map(|key| props[key].as_str())
        .filter(|id| !id.is_empty());
    if remote_stream(props) {
        return None;
    }
    application_id(ids.next()?)
}

pub fn application_id(raw: &str) -> Option<&str> {
    let app = raw.trim().trim_end_matches(".desktop");
    (!app.is_empty()
        && app.len() <= 128
        && app
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c)))
    .then_some(app)
}

fn has_process_identity(props: &Value) -> bool {
    !props["application.process.id"].is_null()
        || APP_KEYS
            .into_iter()
            .any(|key| !props[key].is_null() && props[key] != "")
}

/// Only an unambiguous active application on this pair can select a profile.
/// Distinguish silence from inconclusive observations.
pub async fn active_app(bus: &zbus::Connection, address: bluer::Address) -> Result<Option<String>> {
    let sink = Sink::find(address).await?;
    let streams = streams().await?;
    let mut active = None;
    for stream in sink
        .active_inputs(&streams)
        .context("Unknown audio route")?
    {
        if stream["mute"] == true {
            continue;
        }
        let props = &stream["properties"];
        if !has_process_identity(props) {
            // Labels alone need a single stream verified by its local MPRIS player.
            let icon = props["application.icon_name"]
                .as_str()
                .and_then(application_id)
                .context("Unknown audio application")?;
            let confirmed = timeout(
                Duration::from_secs(2),
                playback::confirmed_profile_app(bus, address, &sink, &streams),
            )
            .await??;
            ensure!(
                confirmed.as_deref() == Some(icon),
                "Unknown audio application"
            );
            return Ok(confirmed);
        }
        let app = app_id(props).context("Unknown audio application")?;
        ensure!(
            active.is_none_or(|previous| previous == app),
            "Ambiguous audio"
        );
        active = Some(app);
    }
    Ok(active.map(str::to_owned))
}

mod conversation;
pub use conversation::{Conversation, ConversationPolicy, Fade};
mod playback;
pub use playback::{
    PausePolicy, Paused, Playback, Player, Speech, Wear, pause_routed, skip_routed, streams,
};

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

#[derive(Default)]
pub struct Output {
    pub sink: Option<Sink>,
    pub stereo_losses: u64,
}

impl Output {
    pub fn stereo(&self) -> bool {
        self.sink.as_ref().is_some_and(|s| s.stereo_a2dp)
    }

    pub fn update(&mut self, current: Option<Sink>) -> bool {
        if self.sink == current {
            return false;
        }
        // A slow receiver can miss both a loss and a recovery between reads.
        // So can a slow read here, but a recreated output has a new index.
        let kept = matches!((&self.sink, &current), (Some(old), Some(new))
            if new.stereo_a2dp && new.index == old.index);
        if self.stereo() && !kept {
            self.stereo_losses += 1;
        }
        self.sink = current;
        true
    }
}

/// Stop the subscriber (and its child) when the Bluetooth session goes away.
pub fn monitor(address: bluer::Address) -> watch::Receiver<Output> {
    let (tx, rx) = watch::channel(Output::default());
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _=tx.closed()=>return,
                _=listen(address,&tx)=>{}
            }
            tx.send_if_modified(|output| output.update(None));
            tokio::select! {
                _=tx.closed()=>return,
                _=tokio::time::sleep(Duration::from_secs(8))=>{}
            }
        }
    });
    rx
}

async fn listen(address: bluer::Address, tx: &watch::Sender<Output>) -> Result<()> {
    let mut child = Command::new("pactl")
        .arg("subscribe")
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let output = child.stdout.take().context("No output from pactl")?;
    let mut events = BufReader::new(output).lines();
    refresh(address, tx).await?;
    while let Some(event) = events.next_line().await? {
        if ["on sink #", "on card #", "on server"]
            .iter()
            .any(|kind| event.contains(kind))
        {
            refresh(address, tx).await?;
        }
    }
    Ok(())
}

// Reporting a failed read as a missing output would end an HD microphone call,
// and no later event is guaranteed to correct it. If retries fail too, the
// monitor reports the output missing, then restarts and reads it again.
async fn refresh(address: bluer::Address, tx: &watch::Sender<Output>) -> Result<()> {
    let (sink, retried) =
        read_output(|| Sink::monitored(address), |s| s.default_output.is_some()).await?;
    // The session may have read back a command's result during the retries. If the
    // output has since changed back, it equals the last one sent here.
    tx.send_if_modified(|output| output.update(sink) || retried);
    Ok(())
}

// Reads can fail while the computer is busy. Also returns whether one was retried.
async fn read_output<F>(
    read: impl Fn() -> F,
    complete: impl Fn(&Sink) -> bool,
) -> Result<(Option<Sink>, bool)>
where
    F: Future<Output = Result<Option<Sink>>>,
{
    let mut attempt = 1;
    let mut partial = None;
    loop {
        match read().await {
            // The server might not send another event after a failed default query.
            Ok(Some(sink)) if attempt < 3 && !complete(&sink) => partial = Some(sink),
            Ok(sink) => return Ok((sink, attempt > 1)),
            // A failed retry cannot invalidate a stereo output we just saw.
            Err(error) if attempt == 3 => {
                return partial.map(|sink| (Some(sink), true)).ok_or(error);
            }
            Err(_) => {}
        }
        attempt += 1;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
