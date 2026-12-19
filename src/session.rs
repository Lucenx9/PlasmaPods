mod connection;
use connection::Restore;
mod controls;
mod forget;
mod hd;
mod listening;

use crate::{
    bluetooth::{self, Catalog, Link, Pair},
    ipc::{Published, Request},
    preferences::Preferences,
};
use anyhow::{Context, Result};
use plasmapods::audio::{self, Sink};
use plasmapods::{Model, Session};
use serde::Serialize;
use std::collections::HashMap;
use tokio::sync::{mpsc, watch};

#[derive(Default, Serialize)]
struct State {
    revision: u64,
    #[serde(flatten)]
    microphone: crate::microphone::Microphone,
    #[serde(rename = "rememberedHD")]
    remembered_hd: Option<crate::microphone::Mode>,
    #[serde(rename = "microphoneSide")]
    microphone_side: Option<u8>,
    #[serde(rename = "savedControls")]
    saved_controls: crate::preferences::Controls,
    #[serde(skip)]
    save_pending_mode: Option<u8>,
    #[serde(skip)]
    readback_at: Option<Instant>,
    #[serde(skip)]
    hd_ear_deadline: Option<Instant>,
    #[serde(skip)]
    hd_playback: &'static str,
    demo: bool,
    pairs: Vec<Pair>,
    current: Option<String>,
    indicator: bool,
    osd: bool,
    default_output: bool,
    restore: bool,
    profiles: crate::profiles::Profiles,
    history_enabled: bool,
    history: crate::history::View,
    proximity: bool,
    nearby_ids: Vec<String>,
    #[serde(rename = "keyRemovals")]
    key_removals: std::collections::BTreeMap<String, crate::proximity::Removal>,
    nearby: crate::proximity::Snapshots,
    #[serde(rename = "lidPopup")]
    lid_popup: bool,
    #[serde(rename = "pauseLast")]
    pause_last: bool,
    #[serde(rename = "duckMode")]
    duck_mode: u8,
    #[serde(rename = "duckResume")]
    duck_resume: bool,
    #[serde(rename = "autoConnect")]
    auto_connect: bool,
    #[serde(rename = "exportBattery")]
    export_battery: bool,
    battery_unavailable: bool,
    #[serde(flatten)]
    session: Session,
    name: String,
    modes: Vec<u8>,
    cycle_mask: u8,
    muted: bool,
    volume: Option<u8>,
    codec: String,
    popup: bool,
    resume: bool,
    duck: u8,
    language: u8,
}

impl State {
    async fn refresh_microphone(
        &mut self,
        link: &impl crate::microphone::Transport,
        stereo: bool,
    ) -> Result<()> {
        let eligible = stereo
            && self.session.status == "ready"
            && self
                .session
                .device
                .model
                .is_some_and(|model| model.recording);
        self.microphone.available(link, eligible).await
    }

    fn already_selected(&self, req: &Request) -> bool {
        req.key == "select" && self.session.status == "ready" && self.current == req.text
    }

    fn update_pairs(&mut self, update: Result<Option<Vec<Pair>>>) -> bool {
        let pairs = match update {
            Ok(pairs) => pairs.unwrap_or_default(),
            Err(error) => {
                eprintln!("Could not refresh Bluetooth devices: {error}");
                return true;
            }
        };
        let active = |pair: &&Pair| Some(&pair.id) == self.current.as_ref();
        let Some(current) = pairs.iter().find(active).filter(|pair| pair.connected) else {
            return false;
        };
        // Preserve the name reported by AACP unless the Bluetooth alias changed.
        if self
            .pairs
            .iter()
            .find(active)
            .is_none_or(|old| old.name != current.name)
        {
            self.name.clone_from(&current.name);
        }
        self.pairs = pairs;
        true
    }

    fn publish(&mut self, tx: &watch::Sender<Published>) -> Result<()> {
        self.modes = self.session.device.available_modes();
        self.cycle_mask = self.session.device.cycle_mask();
        let mut next = Published {
            json: serde_json::to_string(self)?,
            current: self.current.clone(),
            serials: self.session.device.details.serials.clone(),
        };
        // Private serials can change without changing the JSON returned by Wait.
        if next.json != tx.borrow().json {
            self.revision += 1;
            next.json = serde_json::to_string(self)?;
        }
        if next != *tx.borrow() {
            tx.send_replace(next);
        }
        Ok(())
    }
    fn demo_audio(&mut self, key: &str, value: u8) -> Result<()> {
        match (key, value) {
            ("output", 1) => self.default_output = true,
            ("volume", 0..=100) => self.volume = Some(value),
            ("mute", 0..=1) => self.muted = value == 1,
            _ => anyhow::bail!("Command unavailable"),
        }
        Ok(())
    }

    fn simulate(&mut self, model: Model) {
        self.demo = true;
        self.microphone.demo(model.recording);
        self.session.status = "ready";
        self.name = model.name.into();
        self.session.device = plasmapods::Device {
            model: Some(model),
            headphones: model.headphones,
            ..Default::default()
        };
        self.session.device.firmware = Some("DEMO".into());
        self.session.device.extra_firmware = [
            Some("DEMO2".into()),
            Some("1.0.0".into()),
            Some("9441861".into()),
        ];
        self.session.device.details.serials[0] = Some("DEMO123".into());
        if self.session.device.supports("optimized") {
            self.session
                .device
                .receive(&[4, 0, 4, 0, 9, 0, 0x3b, 1, 0, 0, 0]);
        }
        self.volume = Some(62);
        self.codec = "AAC".into();
        let battery: &[u8] = if model.headphones {
            &[4, 0, 4, 0, 4, 0, 1, 1, 1, 81, 2, 0]
        } else {
            &[
                4, 0, 4, 0, 4, 0, 3, 4, 1, 86, 2, 0, 2, 1, 92, 2, 0, 8, 1, 64, 1, 0,
            ]
        };
        self.session.device.receive(battery);
        self.session.device.receive(&[4, 0, 4, 0, 6, 0, 0, 0]);
        for (key, value) in [
            (
                "mode",
                if self.session.device.supports("level") {
                    4
                } else {
                    2
                },
            ),
            ("level", 42),
            ("conversation", 1),
            ("one", 0),
            ("personal", 0),
            ("microphone", 0),
            ("hold", 0),
            ("allowOff", 1),
            ("cycle", 6),
            ("press", 0),
            ("swipe", 1),
            ("swipeInterval", 1),
            ("chime", 75),
            ("crown", 0),
            ("calls", 0),
        ] {
            if let Some(frame) = self.session.device.command(key, value) {
                self.session.device.receive(&frame);
            }
        }
    }
}

use anyhow::ensure;
use tokio::time::{Duration, Instant, timeout};

pub async fn run(
    demo: Option<Vec<Model>>,
    tx: watch::Sender<Published>,
    rx: mpsc::Receiver<Request>,
    bus: &zbus::Connection,
) -> Result<()> {
    let mut app = App {
        state: State {
            demo: demo.is_some(),
            session: Session::new("starting", false),
            popup: true,
            ..State::default()
        },
        tx,
        rx,
        bus,
        last_notice: None,
        preferred: None,
        trigger: Default::default(),
        restore: Restore::default(),
        prefs: Preferences::default(),
        nearby: crate::proximity::Service::new(bus),
        playback: Default::default(),
        history: Default::default(),
        conversation: None,
        volume_restore: HashMap::new(),
    };
    if let Some(model) = demo {
        return app.demo(model).await;
    }
    app.prefs = Preferences::load();
    app.apply_preferences();
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let result = tokio::select! {
        result = app.live() => result,
        _ = term.recv() => Ok(()),
        _ = interrupt.recv() => Ok(()),
    };
    app.stop_conversation();
    let restores = std::mem::take(&mut app.volume_restore);
    let restore = async {
        for restore in restores.into_values() {
            let _ = restore.await;
        }
    };
    tokio::join!(restore, app.state.microphone.shutdown());
    result
}

async fn wait_until(deadline: Option<Instant>) {
    match deadline {
        Some(when) => tokio::time::sleep_until(when).await,
        None => std::future::pending().await,
    }
}

#[derive(Default)]
struct Startup {
    subscribed: bool,
    deferred: crate::preferences::Controls,
    allow_restore: bool,
    restore_at: Option<Instant>,
    replaying: bool,
}

struct App<'a> {
    state: State,
    tx: watch::Sender<Published>,
    rx: mpsc::Receiver<Request>,
    bus: &'a zbus::Connection,
    history: crate::history::History,
    playback: audio::Playback,
    conversation: Option<audio::Conversation>,
    // Each pair keeps its own pending restore until it reconnects.
    volume_restore: HashMap<bluer::Address, tokio::task::JoinHandle<Option<audio::Fade>>>,
    prefs: Preferences,
    nearby: crate::proximity::Service,
    preferred: Option<String>,
    trigger: crate::profiles::Trigger,
    restore: Restore,
    last_notice: Option<(bluer::Address, Instant)>,
}
impl App<'_> {
    fn publish(&mut self) -> Result<()> {
        if !self.state.demo {
            self.nearby.configure(&self.state.pairs, &self.prefs);
        }
        self.state.nearby_ids = self
            .state
            .pairs
            .iter()
            .filter(|pair| self.prefs.get(Some(&pair.preference_key())).proximity)
            .map(|pair| pair.id.clone())
            .collect();
        // Acknowledge the shared wakeup before reading the wallet worker's result.
        self.state.nearby = self.nearby.snapshots(&self.state.nearby_ids);
        self.state.key_removals = self.nearby.removals(&self.state.pairs);
        self.state.history = self.history.view(
            self.preference_key().as_deref(),
            self.state.history_enabled,
            self.state.demo,
        );
        self.state.publish(&self.tx)
    }
    fn reset(&mut self, status: &'static str) {
        if status == "radio" {
            self.state.pairs.clear();
            self.state.current = None;
            self.restore = Restore::default();
        }
        self.history.disconnect();
        if self.state.demo || status == "radio" {
            self.trigger = Default::default();
        }
        self.playback = Default::default();
        self.stop_conversation();
        self.state = State {
            revision: self.state.revision,
            demo: self.state.demo,
            pairs: std::mem::take(&mut self.state.pairs),
            current: self.state.current.take(),
            session: Session::new(status, false),
            ..Default::default()
        };
        if status == "unavailable"
            && let Ok(pair) = self.pair(self.state.current.as_deref())
        {
            self.state.name = pair.name.clone();
        }
        self.apply_preferences();
    }
    fn pair(&self, id: Option<&str>) -> Result<&Pair> {
        self.state
            .pairs
            .iter()
            .find(|p| Some(p.id.as_str()) == id)
            .context("Device unavailable")
    }
    fn preference_key(&self) -> Option<String> {
        self.pair(self.state.current.as_deref())
            .ok()
            .map(Pair::preference_key)
    }
    fn apply_preferences(&mut self) {
        let prefs = self.prefs.get(self.preference_key().as_deref());
        self.state.session.pause = prefs.pause;
        self.state.resume = prefs.resume;
        self.state.duck = prefs.duck;
        self.state.history_enabled = prefs.history && self.state.current.is_some();
        self.state.popup = prefs.popup;
        self.state.session.set_alerts(prefs.alerts);
        self.state.restore = prefs.preset.is_some();
        self.state.remembered_hd = prefs.remembered_hd;
        self.state.saved_controls = self.prefs.controls(self.preference_key().as_deref());
        self.state.microphone_side = prefs.microphone_side.filter(|side| *side <= 2);
        self.state.profiles = self
            .preference_key()
            .and_then(|id| self.prefs.profiles.get(&id).cloned())
            .unwrap_or_default();
        self.state.osd = prefs.osd;
        self.state.proximity = prefs.proximity;
        self.state.lid_popup = prefs.proximity && prefs.lid_popup;
        self.state.pause_last = prefs.pause_last;
        self.state.duck_mode = prefs.duck_mode;
        self.state.duck_resume = prefs.duck_resume;
        self.state.auto_connect = prefs.proximity && prefs.auto_connect;
        self.state.export_battery = prefs.export_battery;
        self.state.language = self.prefs.language;
        self.state.indicator = self.prefs.indicator;
        if !self.state.resume {
            self.playback.cancel_resume()
        }
    }
    fn record_battery(&mut self) -> Result<()> {
        if self.state.history_enabled {
            let key = self.preference_key().context("Device unavailable")?;
            self.history
                .record(&key, &self.state.session.device, self.state.demo)?;
        }
        Ok(())
    }

    fn history_command(&mut self, req: &Request) -> Result<()> {
        if req.key == "eraseAllHistory" && req.value == 1 {
            let mut next = self.prefs.clone();
            next.disable_history();
            self.commit_preferences(next)?;
            return self.history.erase_all(self.state.demo);
        }
        let key = self.preference_key().context("Device unavailable")?;
        match (req.key.as_str(), req.value, self.state.session.status) {
            ("clearHistory", 1, _) => self.history.clear(&key, self.state.demo),
            ("history", 0, _) => {
                self.preference("history", 0)?;
                self.history.clear(&key, self.state.demo)
            }
            ("history", 1, "ready") if self.state.history_enabled => Ok(()),
            ("history", 1, "ready") => {
                // A failed save must leave existing readings intact.
                self.preference("history", 1)?;
                if let Err(error) = self.history.clear(&key, self.state.demo) {
                    // Otherwise a restart could show readings from before this opt-in.
                    self.preference("history", 0)?;
                    return Err(error);
                }
                // Cached levels can populate the chart but aren't a new report.
                self.history
                    .snapshot(&key, self.state.session.device.levels, self.state.demo)
            }
            _ => anyhow::bail!("Invalid value"),
        }
    }

    fn check_proximity(&self, value: u8) -> Result<()> {
        let device = &self.state.session.device;
        ensure!(
            value == 1 && device.model.is_some() && !device.headphones,
            "Command unavailable"
        );
        Ok(())
    }

    fn preference(&mut self, key: &str, v: u8) -> Result<()> {
        if key == "proximity" {
            self.check_proximity(v)?;
        }
        if matches!(key, "duck" | "duckMode" | "duckResume") {
            ensure!(
                self.state.session.device.supports("conversation"),
                "Command unavailable"
            );
        }
        let mut next = self.prefs.clone();
        if key == "restore" {
            let address = self.preference_key().context("Device unavailable")?;
            let preset = match v {
                0 => None,
                1 => Some(crate::preferences::Preset::capture(&self.state.session)?),
                _ => anyhow::bail!("Invalid value"),
            };
            next.set_preset(address, preset);
        } else {
            next.update(self.preference_key(), key, v)?;
        }
        self.commit_preferences(next)
    }

    fn commit_preferences(&mut self, next: Preferences) -> Result<()> {
        self.save_preferences(&next)?;
        self.prefs = next;
        self.apply_preferences();
        Ok(())
    }
    fn save_preferences(&self, next: &Preferences) -> Result<()> {
        if !self.state.demo {
            next.save().context("Could not save settings")?
        }
        Ok(())
    }
    async fn show_demo(&mut self, id: Option<&str>) -> Result<()> {
        let pair = self.pair(id)?.clone();
        self.reset("ready");
        self.state.current = Some(pair.id.clone());
        for item in &mut self.state.pairs {
            item.connected = item.id == pair.id;
        }
        self.apply_preferences();
        self.state
            .simulate(pair.demo.context("Device unavailable")?);
        self.state.name = pair.name;
        self.restore_microphone_side(None).await;
        self.restore_controls(None).await;
        self.restore_listening(None).await;
        Ok(())
    }
    async fn demo(&mut self, models: Vec<Model>) -> Result<()> {
        self.state.pairs = models
            .into_iter()
            .enumerate()
            .map(|(i, m)| Pair::simulated(i, m))
            .collect();
        self.show_demo(Some("demo-0")).await?;
        self.publish()?;
        loop {
            let req = tokio::select! {
                _ = self.nearby.changed() => { self.publish()?; continue; }
                req = self.rx.recv() => match req { Some(req) => req, None => break },
            };
            if req.reply.is_closed() {
                continue;
            }
            let result = self.demo_request(&req).await;
            self.finish_request(req, result, false)?;
        }
        Ok(())
    }
    async fn demo_request(&mut self, req: &Request) -> Result<()> {
        self.check_target(req)?;
        match req.key.as_str() {
            "demoLid" => self.demo_lid(req.value),
            "history" | "clearHistory" | "eraseAllHistory" => self.history_command(req),
            "forgetPair" | "retryKeys" => self.erase_pair(req, None).await,
            "forget" if self.state.session.status != "ready" => self.forget(req.text.as_deref()),
            "select" if self.state.already_selected(req) => Ok(()),
            "select" => self.show_demo(req.text.as_deref()).await,
            "connect" => self.show_demo(req.target.as_deref()).await,
            "language" | "indicator" => {
                self.preference(&req.key, req.value)?;
                self.publish()
            }
            _ if self.state.session.status != "ready" => anyhow::bail!("AirPods disconnected"),
            "demoApp" => {
                self.on_application(req.text.clone().filter(|s| !s.is_empty()), None, None)
                    .await;
                Ok(())
            }
            "disconnect" => {
                self.reset("offline");
                for pair in &mut self.state.pairs {
                    pair.connected = false
                }
                Ok(())
            }
            _ => self.link_request(req, None).await.map(|_| ()),
        }
    }

    fn demo_lid(&self, value: u8) -> Result<()> {
        ensure!(
            self.state.session.status == "offline" && self.state.proximity && value <= 1,
            "Command unavailable"
        );
        self.nearby.demo_lid(
            self.state
                .current
                .as_deref()
                .context("Device unavailable")?,
            value == 1,
            self.state.lid_popup,
        );
        Ok(())
    }

    fn check_target(&self, req: &Request) -> Result<()> {
        ensure!(req.target == self.state.current, "Device changed");
        Ok(())
    }

    async fn live(&mut self) -> Result<()> {
        loop {
            if let Err(e) = self.monitor_bluez().await {
                self.retry_bluez(e).await?;
            }
        }
    }

    // bluer reports changes to adapters and devices, but a daemon restart
    // can remove all of them without emitting any InterfacesRemoved signals.
    async fn monitor_bluez(&mut self) -> Result<()> {
        use futures_util::StreamExt;
        const BLUEZ: &str = "org.bluez";
        let system = timeout(Duration::from_secs(5), zbus::Connection::system()).await??;
        let dbus = zbus::fdo::DBusProxy::new(&system).await?;
        let mut owners = dbus
            .receive_name_owner_changed_with_args(&[(0, BLUEZ)])
            .await?;
        let session = timeout(Duration::from_secs(5), bluer::Session::new()).await??;
        let mut activate = true;
        loop {
            let available = dbus.name_has_owner(BLUEZ.try_into()?).await?;
            tokio::select! {
                change = owners.next() => {
                    self.bluez_changed().await?;
                    change.context("System bus closed")?;
                    activate = false;
                }
                result = async {
                    if !available {
                        return self.without_bluez(&session, activate).await;
                    }
                    self.watch(&session, &system).await
                } => return result,
            }
        }
    }

    async fn retry_bluez(&mut self, error: anyhow::Error) -> Result<()> {
        eprintln!("BlueZ unavailable: {error}");
        self.reset("radio");
        self.publish()?;
        if let Ok(req) = timeout(Duration::from_secs(5), self.rx.recv()).await {
            self.idle(req.context("Bus closed")?).await;
        }
        Ok(())
    }

    async fn without_bluez(&mut self, session: &bluer::Session, mut activate: bool) -> Result<()> {
        self.reset("radio");
        loop {
            self.publish()?;
            if activate {
                // A discovery request lets D-Bus start BlueZ on startup or explicit Retry.
                let _ = timeout(Duration::from_secs(5), session.default_adapter()).await;
            }
            let req = self.rx.recv().await.context("Bus closed")?;
            activate = req.key == "refresh";
            self.idle(req).await;
        }
    }

    async fn watch(&mut self, session: &bluer::Session, system: &zbus::Connection) -> Result<()> {
        let mut catalog = Catalog::new(session);
        let mut retry = connection::LinkRetry::default();
        loop {
            // Keep the Device1 subscription alive while a read is retried.
            // A BlueZ owner change still cancels this watch and clears the link.
            let device = match catalog.refresh().await {
                Ok(pairs) => self.use_pairs(pairs),
                Err(error) => {
                    self.retry_bluez_read(error, &mut retry).await?;
                    continue;
                }
            };
            retry.observe(device.as_ref().map(bluer::Device::address));
            if let Some(device) = device {
                retry.listen(system, &device).await;
                self.manage_link(device, &mut catalog, &mut retry).await?;
            } else {
                self.wait_for_change(catalog.changed(), &mut retry).await?;
            }
        }
    }

    fn use_pairs(&mut self, pairs: Option<Vec<Pair>>) -> Option<bluer::Device> {
        let powered = pairs.is_some();
        self.state.pairs = pairs.unwrap_or_default();
        self.restore.observe(&self.state.pairs);
        let chosen = self
            .state
            .pairs
            .iter()
            .filter(|p| p.connected)
            .min_by_key(|p| Some(&p.id) != self.preferred.as_ref())
            .or(match self.state.pairs.as_slice() {
                [one] => Some(one),
                _ => None,
            });
        let active = chosen
            .filter(|p| p.connected)
            .and_then(|p| p.device.clone());
        // Preserve manual overrides across an AACP retry on the same Bluetooth link.
        let current = chosen.map(|p| p.id.clone());
        if active.is_none() || current != self.state.current {
            self.trigger = Default::default();
        }
        self.state.current = current;
        let name = chosen.map(|p| p.name.clone()).unwrap_or_default();
        let status = match (powered, self.state.pairs.len()) {
            (false, _) => "radio",
            (_, 0) => "unpaired",
            (_, 1) => "offline",
            _ => "multiple",
        };
        self.reset(status);
        self.state.name = name;
        self.apply_preferences();
        active
    }

    async fn select(&mut self, req: &Request) -> Result<()> {
        let pair = self.pair(req.text.as_deref())?;
        pair.connect().await?;
        self.preferred = Some(pair.id.clone());
        Ok(())
    }

    async fn idle(&mut self, req: Request) -> bool {
        if req.reply.is_closed() {
            return false;
        }
        let result = self.idle_request(&req).await;
        let retry = result.is_ok() && matches!(req.key.as_str(), "refresh" | "select");
        let _ = req.reply.send(result.map(|()| self.state.revision));
        retry
    }

    async fn idle_request(&mut self, req: &Request) -> Result<()> {
        self.check_target(req)?;
        match req.key.as_str() {
            "history" | "clearHistory" | "eraseAllHistory" => {
                self.history_command(req)?;
                self.publish()
            }
            "forgetPair" | "retryKeys" => {
                let result = self.erase_pair(req, None).await;
                self.publish()?;
                result
            }
            "forget" => self.forget(req.text.as_deref()),
            "select" => self.select(req).await,
            "disconnect" if self.state.session.status == "sync" => {
                let device = self
                    .pair(req.target.as_deref())?
                    .device
                    .clone()
                    .context("Device unavailable")?;
                self.disconnect(&device).await
            }
            "connect" if self.state.session.status == "offline" => {
                self.pair(req.target.as_deref())?.connect().await
            }
            "language" | "indicator" => {
                self.preference(&req.key, req.value)?;
                self.publish()
            }
            "refresh" => Ok(()),
            _ => Err(anyhow::anyhow!("AirPods disconnected")),
        }
    }

    async fn manage_link(
        &mut self,
        device: bluer::Device,
        catalog: &mut Catalog<'_>,
        retry: &mut connection::LinkRetry,
    ) -> Result<()> {
        if retry.waiting() {
            self.reset("unavailable");
            return self.wait_for_change(catalog.changed(), retry).await;
        }
        self.reset("sync");
        self.state.name = self.pair(self.state.current.as_deref())?.name.clone();
        self.publish()?;
        match self.connected(device, catalog, retry).await {
            Ok(()) => {
                // The next catalog read decides whether this pair went away.
                self.reset("starting");
                self.publish()
            }
            Err(e) => {
                eprintln!("AACP session ended: {e}");
                retry.failed(self.state.session.status == "ready");
                self.reset("unavailable");
                self.wait_for_change(catalog.changed(), retry).await
            }
        }
    }

    async fn run_link(
        &mut self,
        link: &Link,
        mut disconnected: impl Future<Output = ()> + Unpin,
        catalog: &mut Catalog<'_>,
    ) -> Result<()> {
        use futures_util::StreamExt;
        let updates = catalog.updates();
        futures_util::pin_mut!(updates);
        let mut frame = [0; 4096];
        let mut stereo = false;
        let mut restore_hd = true;
        self.state.wait_for_ear_report();
        self.start_conversation(link.device.address());
        let mut battery = crate::battery_provider::Provider::new(&link.device);
        let mut sink = audio::monitor(link.device.address());
        let applications = crate::profiles::applications(self.bus, link.device.address());
        futures_util::pin_mut!(applications);
        let mut deadline = Instant::now() + Duration::from_secs(12);
        let mut startup = self.startup()?;
        loop {
            tokio::select! {
                n = self.state.microphone.input().control(link, &mut frame) => {
                    match n {
                        Ok(Some(size)) => self.handle_frame(link, &mut frame[..size], &mut startup).await?,
                        Ok(None) => self.state.microphone.stop_stray_stream(link).await,
                        Err(error) => return bluetooth::finish_after_read_error(error, &mut disconnected).await,
                    }
                }
                _ = wait_until(self.state.readback_at), if self.state.session.pending.is_none() => self.request_missing_reports(link).await,
                _ = wait_until(self.state.hd_ear_deadline) => self.state.hd_ear_deadline = None,
                _ = wait_until(self.edit_deadline()) => self.expire_edits(),
                _ = wait_until(startup.restore_at) => {
                    self.consume_restore(&mut startup);
                    self.restore_listening(Some(link)).await;
                    deadline = Instant::now() + Duration::from_secs(4);
                }
                Some(req) = self.rx.recv() => {
                    let was_pending = self.state.session.pending.is_some();
                    if self.request(req, Some(link), &mut startup).await? {return Ok(());}
                    self.update_mode_deadline(was_pending, &mut deadline);
                }
                change = self.state.microphone.changed() => self.state.advance_hd(change, link, &sink).await,
                _ = &mut disconnected => return Ok(()),
                Some(update) = updates.next() => {
                    if !self.refresh_pairs(update) {
                        return Ok(());
                    }
                }
                Some(app) = applications.next(), if self.rules_enabled(&startup) => {
                    self.on_application(app, Some(link), Some(&mut startup)).await;
                    deadline = Instant::now() + Duration::from_secs(4);
                }
                _ = self.nearby.changed() => {},
                _ = self.state.history.expired() => {},
                unavailable = battery.unavailable() => self.state.battery_unavailable = unavailable,
                result = sink.changed() => {
                    result.context("Audio monitor stopped")?;
                    stereo = self.sync_audio(sink.borrow_and_update().as_ref());
                }
                _ = tokio::time::sleep_until(deadline), if self.waiting() => self.state.session.expire()?,
            }
            self.state.refresh_microphone(link, stereo).await?;
            self.restore_hd(link, &mut restore_hd).await?;
            battery.update(self.state.export_battery, &self.state.session.device);
            self.publish()?;
        }
    }

    async fn handle_frame(
        &mut self,
        link: &Link,
        data: &mut [u8],
        startup: &mut Startup,
    ) -> Result<()> {
        if data.starts_with(&[4, 0, 4, 0, 0x31, 0]) {
            self.nearby.receive(link.device.address(), data);
            zeroize::Zeroize::zeroize(data);
            return Ok(());
        }
        if !startup.subscribed && data.starts_with(&[1, 0, 4, 0]) {
            startup.subscribed = true;
            link.subscribe().await?;
        }
        // Allow initial reports to settle once, unless a manual command intervenes.
        let waiting_for_model = self.state.session.device.model.is_none();
        self.report(link, data).await;
        if waiting_for_model && self.state.session.device.model.is_some() {
            self.replay_saved(Some(link), startup).await;
        } else if !startup.deferred.is_empty() {
            self.retry_deferred(startup, Some(link)).await;
        }
        self.finish_replay(startup);
        self.schedule_restore(startup);
        Ok(())
    }

    fn rules_enabled(&self, startup: &Startup) -> bool {
        startup.restore_at.is_none()
            && self.state.profiles.automated()
            && self.state.session.device.settings.contains_key("mode")
            && self.state.session.device.supports("mode")
            && !self.waiting()
    }

    fn waiting(&self) -> bool {
        self.state.session.pending.is_some() || self.state.session.status == "sync"
    }

    // Unrelated requests must not extend an outstanding mode change.
    fn update_mode_deadline(&self, was_pending: bool, deadline: &mut Instant) {
        if !was_pending && self.state.session.pending.is_some() {
            *deadline = Instant::now() + Duration::from_secs(4);
        }
    }

    async fn request(
        &mut self,
        req: Request,
        link: Option<&Link>,
        startup: &mut Startup,
    ) -> Result<bool> {
        if req.reply.is_closed() {
            return Ok(false);
        }
        let result = self.link_request(&req, link).await;
        let quit = matches!(result, Ok(true));
        // A rejected, stale, or unrelated request must not cancel the active pair's restore.
        if result.is_ok() {
            self.after_request(&req, quit, startup).await;
        } else {
            self.schedule_restore(startup);
        }
        self.finish_request(req, result.map(|_| ()), quit)
    }

    fn finish_request(&mut self, req: Request, result: Result<()>, quit: bool) -> Result<bool> {
        if quit {
            self.reset("starting");
        }
        self.publish()?;
        let _ = req.reply.send(result.map(|()| self.state.revision));
        Ok(quit)
    }

    async fn link_request(&mut self, req: &Request, link: Option<&Link>) -> Result<bool> {
        self.check_target(req)?;
        if self.state.already_selected(req) {
            return Ok(false);
        }
        if req.key == "select" {
            self.pair(req.text.as_deref())?;
            if let Some(link) = link {
                self.state.microphone.stop(link).await;
            }
            self.select(req).await?;
            return Ok(true);
        }
        self.apply(req, link).await?;
        if self.state.profiles.automated() && req.is_listening() {
            self.trigger.manual();
        }
        Ok(req.key == "disconnect")
    }

    pub(super) async fn restore_volume(&mut self) {
        self.playback.cancel_conversation();
        if let Some(worker) = &self.conversation {
            worker.limit(100, false).await
        }
    }

    async fn conversation_event(&mut self, frame: &[u8]) {
        let state = &self.state;
        let policy = audio::ConversationPolicy {
            mode: state.duck_mode,
            volume: state.duck,
            resume: state.duck_resume,
        };
        if let Some(speech) = policy.speech(&state.session.device, frame)
            && let Some(worker) = &self.conversation
        {
            let action = self.playback.conversation(self.bus, worker, speech);
            let _ = timeout(Duration::from_secs(2), action).await;
        }
    }

    async fn report(&mut self, link: &Link, frame: &[u8]) {
        let device = &self.state.session.device;
        let address = link.device.address();
        let before = device.worn;
        if let Some(press) = device.press(frame) {
            let _ = timeout(
                Duration::from_secs(2),
                self.playback.skip(self.bus, address, press),
            )
            .await;
            return;
        }
        let was_disabled = device.conversation_disabled();
        let Some(event) = self.state.session.report(frame) else {
            self.conversation_event(frame).await;
            return;
        };
        if !was_disabled && self.state.session.device.conversation_disabled() {
            self.restore_volume().await;
        }
        self.confirm_manual_mode(event.mode);
        self.update_readings(frame);
        if event.connected {
            self.on_ready(link).await;
        }
        if let Some(level) = event.low_charge {
            tokio::spawn(audio::notify(self.state.language, Some(level)));
        }
        self.wear_change(address, before, event.pause).await;
    }

    fn update_readings(&mut self, frame: &[u8]) {
        if frame.starts_with(&[4, 0, 4, 0, 0x1d, 0])
            && let Some(alias) = &self.state.session.device.details.alias
        {
            self.state.name.clone_from(alias);
        }
        if frame.starts_with(&[4, 0, 4, 0, 4, 0]) && self.record_battery().is_err() {
            self.state.session.error = "Battery history unavailable".into();
        }
    }

    async fn wear_change(&mut self, address: bluer::Address, before: Option<u8>, pause: bool) {
        let worn = self.state.session.device.worn;
        if before != worn {
            self.playback.cancel_conversation();
        }
        if let Some(change) = audio::Wear::with_policy(
            before,
            worn,
            audio::PausePolicy {
                enabled: pause,
                resume: self.state.resume,
                last_only: self.state.pause_last,
            },
        ) {
            let action = self.playback.wear(self.bus, address, change);
            let _ = timeout(Duration::from_secs(2), action).await;
        }
    }
    async fn on_ready(&mut self, link: &Link) {
        if self.state.proximity && link.send(crate::proximity::REQUEST).await.is_err() {
            self.state.session.error = "Could not request proximity keys".into();
        }
        if self.state.popup {
            self.notify_once(link.device.address());
        }
    }

    fn notify_once(&mut self, address: bluer::Address) {
        if self.last_notice.is_some_and(|(previous, time)| {
            previous == address && time.elapsed() < Duration::from_secs(30)
        }) {
            return;
        }
        self.last_notice = Some((address, Instant::now()));
        tokio::spawn(audio::notify(self.state.language, None));
    }

    /// Returns whether the output plays stereo A2DP.
    fn sync_audio(&mut self, sink: Option<&Sink>) -> bool {
        self.state.default_output = sink.is_some_and(|s| s.default_output);
        self.state.volume = sink.map(|s| s.volume);
        self.state.muted = sink.is_some_and(|s| s.muted);
        self.state.codec = sink.map(|s| s.codec.clone()).unwrap_or_default();
        sink.is_some_and(|s| s.stereo_a2dp)
    }

    async fn change_audio(&mut self, req: &Request, link: &Link) -> Result<()> {
        let address = link.device.address();
        if let ("volume", 0..=100, Some(worker)) = (req.key.as_str(), req.value, &self.conversation)
        {
            worker.manual().await?;
        }
        Sink::find(address).await?.set(&req.key, req.value).await?;
        self.sync_audio(Sink::monitored(address).await.ok().as_ref());
        Ok(())
    }
    async fn apply(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        if matches!(
            req.key.as_str(),
            "history" | "clearHistory" | "eraseAllHistory"
        ) {
            return self.history_command(req);
        }
        ensure!(
            self.state.session.status == "ready" || req.key == "disconnect",
            "Controls unavailable"
        );
        match (req.key.as_str(), link) {
            ("microphone", _) => self.choose_microphone_side(req.value, link).await,
            ("hdMic" | "hdMicStereo" | "sessionHD" | "rememberHD", _) => {
                self.hd_request(req, link).await
            }
            ("profileApply", _) => {
                self.apply_preset(self.state.profiles.get(req.value)?, link)
                    .await
            }
            ("profileSave" | "profileDelete" | "profileRule" | "profileDetect", _) => {
                self.edit_profile(req, link).await
            }
            ("forgetPair" | "retryKeys", _) => self.erase_pair(req, link).await,
            ("forget", _) => self.forget(req.text.as_deref()),
            ("proximity", _) if req.value == 0 => self.forget(req.target.as_deref()),
            ("proximity", Some(link)) => {
                self.check_proximity(req.value)?;
                // This task reads the response only after the preference is committed and published.
                link.send(crate::proximity::REQUEST)
                    .await
                    .context("Could not request proximity keys")?;
                self.preference(&req.key, req.value)
            }
            (
                "pause" | "popup" | "alerts" | "osd" | "exportBattery" | "proximity"
                | "autoConnect" | "lidPopup" | "pauseLast" | "duckMode" | "duckResume" | "restore"
                | "language" | "resume" | "duck" | "indicator",
                _,
            ) => self.preference(&req.key, req.value),
            ("disconnect", Some(link)) => {
                self.state.microphone.stop(link).await;
                self.disconnect(&link.device).await
            }
            (key @ ("volume" | "mute" | "output"), audio) => match audio {
                Some(link) => self.change_audio(req, link).await,
                None => self.state.demo_audio(key, req.value),
            },
            ("rename", _) => {
                self.rename(req.text.as_deref().context("Invalid value")?, link)
                    .await
            }
            _ => match req.remembered_control() {
                Some(key) => self.choose_control(key, req.value, link).await,
                None => self.control(&req.key, req.value, link).await,
            },
        }
    }

    async fn rename(&mut self, name: &str, link: Option<&Link>) -> Result<()> {
        let packet = self
            .state
            .session
            .device
            .rename(name)
            .context("Invalid AirPods name")?;
        if let Some(link) = link {
            return link.send(&packet).await.context("Could not send command");
        }
        self.state.name = name.to_owned();
        if let Some(pair) = self
            .state
            .pairs
            .iter_mut()
            .find(|p| Some(&p.id) == self.state.current.as_ref())
        {
            pair.name = name.to_owned();
        }
        Ok(())
    }

    async fn control(&mut self, key: &str, value: u8, link: Option<&Link>) -> Result<()> {
        let frame = self
            .state
            .session
            .device
            .command(key, value)
            .context("Command unavailable")?;
        if key == "mode" {
            if !self.state.session.needs_mode(value) {
                // A newer choice supersedes an unconfirmed one, even without a write.
                self.state.save_pending_mode = None;
                self.state.session.error.clear();
                return Ok(());
            }
            ensure!(
                self.state.session.pending.is_none(),
                "Listening mode change in progress"
            );
            self.state.save_pending_mode = None;
        }
        if let Some(link) = link {
            link.send(&frame).await.context("Could not send command")?;
        }
        if link.is_some() || key == "stem" {
            self.state.session.sent(key, value);
            self.schedule_readback(key);
        } else {
            self.state.session.report(&frame);
        }
        // Profiles and reconnects can also turn detection off without a reply.
        if key == "conversation" && value == 0 {
            self.restore_volume().await;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SilentLink;
    impl crate::microphone::Transport for SilentLink {
        async fn transmit(&self, _: &[u8]) -> Result<()> {
            panic!("Showing the HD option must not send microphone commands")
        }
    }

    #[tokio::test]
    async fn saved_hd_waits_for_a_worn_bud_after_opening_the_case() {
        use crate::microphone::Mode;
        let mut state = State {
            remembered_hd: Some(Mode::Stereo),
            ..Default::default()
        };
        state.wait_for_ear_report();
        state.session.device.model = Model::lookup("A3053");
        let mut pending = true;
        for (primary, expected) in [(2, None), (1, None), (0, Some(Mode::Stereo)), (0, None)] {
            state.session.report(&[4, 0, 4, 0, 6, 0, primary, 2]);
            state.refresh_microphone(&SilentLink, true).await.unwrap();
            assert!(state.microphone.can_enable());
            assert_eq!(state.due_hd(&mut pending), expected);
        }
    }

    #[tokio::test]
    async fn missing_ear_report_delays_only_automatic_hd() {
        use crate::microphone::Mode;
        let mut state = State {
            remembered_hd: Some(Mode::Plain),
            ..Default::default()
        };
        state.session.status = "ready";
        state.wait_for_ear_report();
        state.session.device.model = Model::lookup("A3056");
        state.refresh_microphone(&SilentLink, true).await.unwrap();
        let mut pending = true;
        assert_eq!(state.due_hd(&mut pending), None);
        assert!(state.microphone.can_enable());
        state.hd_ear_deadline = None;
        assert_eq!(state.due_hd(&mut pending), Some(Mode::Plain));
        assert_eq!(state.due_hd(&mut pending), None);
    }

    #[tokio::test]
    async fn saved_hd_returns_when_stereo_comes_back_on_the_same_connection() {
        use crate::microphone::Mode;
        let mut state = State {
            remembered_hd: Some(Mode::Stereo),
            ..Default::default()
        };
        state.session.status = "ready";
        state.session.device.model = Model::lookup("A3048");
        let mut pending = true;
        for stereo in [true, false, true] {
            state.refresh_microphone(&SilentLink, stereo).await.unwrap();
            assert_eq!(state.due_hd(&mut pending), stereo.then_some(Mode::Stereo));
            assert_eq!(state.due_hd(&mut pending), None);
        }
    }

    #[tokio::test]
    async fn hd_microphone_is_offered_without_starting_capture() {
        let mut state = State::default();
        state.session.status = "ready";
        state.refresh_microphone(&SilentLink, true).await.unwrap();
        assert!(serde_json::to_value(&state.microphone).unwrap()["hdMic"].is_null());
        state.session.device.model = Model::lookup("A3048");
        state.refresh_microphone(&SilentLink, true).await.unwrap();
        assert_eq!(
            serde_json::to_value(&state.microphone).unwrap()["hdMic"],
            "off"
        );
        state.refresh_microphone(&SilentLink, false).await.unwrap();
        assert!(serde_json::to_value(&state.microphone).unwrap()["hdMic"].is_null());
    }

    // AirPods 2 sent no 0x58 audio after START in #214. Apple lists studio
    // recording only for firmware on newer models.
    #[tokio::test]
    async fn hd_microphone_is_offered_only_on_models_that_can_record() {
        let hd = |state: &State| serde_json::to_value(&state.microphone).unwrap()["hdMic"].clone();
        for (number, offered) in [("A2031", false), ("A2096", false), ("A3048", true)] {
            let mut state = State::default();
            state.session.status = "ready";
            state.session.device.model = Model::lookup(number);
            state.refresh_microphone(&SilentLink, true).await.unwrap();
            assert_eq!(hd(&state).is_null(), !offered, "{number}");
            state.remembered_hd = Some(crate::microphone::Mode::Plain);
            let mut pending = true;
            assert_eq!(state.due_hd(&mut pending).is_some(), offered, "{number}");
            assert!(state.remembered_hd.is_some(), "{number}");
            let mut demo = State::default();
            demo.simulate(Model::lookup(number).unwrap());
            assert_eq!(hd(&demo).is_null(), !offered, "demo {number}");
        }
    }

    #[test]
    fn only_a_bluetooth_reconnect_rearms_the_preset() {
        let mut pair = Pair::simulated(0, Model::lookup("A3048").unwrap());
        let mut presets = Restore::default();
        assert!(presets.claim(&pair.id));
        presets.observe(std::slice::from_ref(&pair));
        assert!(!presets.claim(&pair.id));
        pair.connected = false;
        presets.observe(&[pair.clone()]);
        pair.connected = true;
        presets.observe(std::slice::from_ref(&pair));
        assert!(presets.claim(&pair.id));
    }

    #[test]
    fn active_pair_survives_failed_refresh_and_tracks_alias_changes() {
        let model = Model::lookup("A3048").unwrap();
        let mut current = Pair::simulated(0, model);
        let other = Pair::simulated(1, model);
        let mut state = State {
            current: Some(current.id.clone()),
            pairs: vec![current.clone()],
            name: "AACP name".into(),
            session: Session::new("ready", true),
            ..Default::default()
        };
        assert!(state.update_pairs(Err(anyhow::anyhow!("timeout"))));
        assert_eq!(state.pairs.len(), 1);
        assert!(state.update_pairs(Ok(Some(vec![other.clone(), current.clone()]))));
        assert_eq!(state.name, "AACP name");
        current.name = "New alias".into();
        assert!(state.update_pairs(Ok(Some(vec![current.clone()]))));
        assert_eq!(state.name, "New alias");
        assert_eq!(state.session.status, "ready");

        current.connected = false;
        assert!(!state.update_pairs(Ok(Some(vec![current]))));
        assert!(!state.update_pairs(Ok(Some(vec![other]))));
        assert!(!state.update_pairs(Ok(None)));
    }
}

#[cfg(test)]
#[path = "../tests/common/session_lifecycle.rs"]
mod lifecycle;
