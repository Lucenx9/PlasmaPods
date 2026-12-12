use crate::{
    bluetooth::{self, Catalog, Link, Pair},
    ipc::{Published, Request},
    preferences::Preferences,
};
use anyhow::{Context, Result};
use plasmapods::audio::{self, Sink};
use plasmapods::{Model, Session};
use serde::Serialize;
use tokio::sync::{mpsc, watch};

#[derive(Default, Serialize)]
struct State {
    demo: bool,
    pairs: Vec<Pair>,
    current: Option<String>,
    indicator: bool,
    osd: bool,
    default_output: bool,
    restore: bool,
    proximity: bool,
    nearby_ids: Vec<String>,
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
        let next = Published {
            json: serde_json::to_string(self)?,
            current: self.current.clone(),
            serials: self.session.device.details.serials.clone(),
        };
        tx.send_if_modified(|old| {
            if *old == next {
                false
            } else {
                *old = next;
                true
            }
        });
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
        self.session.status = "ready";
        self.name = model.name.into();
        self.session.device = plasmapods::Device {
            model: Some(model),
            headphones: model.headphones,
            ..Default::default()
        };
        self.session.device.firmware = Some("DEMO".into());
        self.session.device.details.serials[0] = Some("DEMO123".into());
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
        restore: Restore::default(),
        prefs: Preferences::default(),
        nearby: crate::proximity::Service::new(bus),
        playback: Default::default(),
        conversation: None,
    };
    if let Some(model) = demo {
        return app.demo(model).await;
    }
    app.prefs = Preferences::load().unwrap_or_default();
    app.apply_preferences();
    loop {
        if let Err(e) = app.monitor_bluez().await {
            eprintln!("BlueZ unavailable: {e}");
        }
        app.reset("radio");
        app.publish()?;
        app.retry().await?;
    }
}

#[derive(Default)]
struct Startup {
    subscribed: bool,
    allow_restore: bool,
    restore_at: Option<Instant>,
}

// Bluetooth sessions outlive AACP sockets. Only a new connection can apply a preset.
#[derive(Default)]
struct Restore(std::collections::HashSet<String>);

impl Restore {
    fn observe(&mut self, pairs: &[Pair]) {
        self.0
            .retain(|id| pairs.iter().any(|pair| pair.connected && pair.id == *id));
    }

    fn claim(&mut self, id: &str) -> bool {
        self.0.insert(id.to_owned())
    }
}

struct App<'a> {
    state: State,
    tx: watch::Sender<Published>,
    rx: mpsc::Receiver<Request>,
    bus: &'a zbus::Connection,
    playback: audio::Playback,
    conversation: Option<audio::Conversation>,
    prefs: Preferences,
    nearby: crate::proximity::Service,
    preferred: Option<String>,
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
        self.state.publish(&self.tx)
    }
    fn reset(&mut self, status: &'static str) {
        if status == "radio" {
            self.state.pairs.clear();
            self.state.current = None;
        }
        self.playback = Default::default();
        self.conversation = None;
        self.state = State {
            demo: self.state.demo,
            pairs: std::mem::take(&mut self.state.pairs),
            current: self.state.current.take(),
            session: Session::new(status, false),
            ..Default::default()
        };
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
        self.state.resume = prefs.pause && prefs.resume;
        self.state.duck = prefs.duck.min(99);
        self.state.popup = prefs.popup;
        self.state.session.set_alerts(prefs.alerts);
        self.state.restore = prefs.preset.is_some();
        self.state.osd = prefs.osd;
        self.state.proximity = prefs.proximity;
        self.state.auto_connect = prefs.proximity && prefs.auto_connect;
        self.state.export_battery = prefs.export_battery;
        self.state.language = self.prefs.language;
        self.state.indicator = self.prefs.indicator;
        if !self.state.resume {
            self.playback.cancel_resume()
        }
    }
    fn forget(&mut self, id: Option<&str>) -> Result<()> {
        let pair = self.pair(id)?;
        let key = pair.preference_key();
        ensure!(self.prefs.get(Some(&key)).proximity, "Command unavailable");
        let mut next = self.prefs.clone();
        next.update(Some(key), "proximity", 0)?;
        if let Some(device) = &pair.device {
            next.save().context("Could not save settings")?;
            self.nearby.forget(device.address(), self.state.language);
        }
        self.prefs = next;
        self.apply_preferences();
        Ok(())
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
        if key == "duck" {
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
        if !self.state.demo {
            next.save().context("Could not save settings")?
        }
        self.prefs = next;
        self.apply_preferences();
        Ok(())
    }
    async fn restore_listening(&mut self, link: Option<&Link>) {
        let Some(preset) = self.prefs.get(self.preference_key().as_deref()).preset else {
            return;
        };
        for (key, value) in preset.changes(&self.state.session.device) {
            if self.control(key, value, link).await.is_err() {
                self.state.session.error = "Could not restore listening settings".into();
                break;
            }
        }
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
        self.restore_listening(None).await;
        Ok(())
    }
    async fn demo(&mut self, models: Vec<Model>) -> Result<()> {
        self.prefs.defaults.pause = true;
        self.state.pairs = models
            .into_iter()
            .enumerate()
            .map(|(i, m)| Pair::simulated(i, m))
            .collect();
        self.show_demo(Some("demo-0")).await?;
        self.publish()?;
        while let Some(req) = self.rx.recv().await {
            if req.reply.is_closed() {
                continue;
            }
            let result = self.demo_request(&req).await;
            self.publish()?;
            let _ = req.reply.send(result);
        }
        Ok(())
    }
    async fn demo_request(&mut self, req: &Request) -> Result<()> {
        self.check_target(req)?;
        match req.key.as_str() {
            "forget" if self.state.session.status != "ready" => self.forget(req.text.as_deref()),
            "select" if self.state.already_selected(req) => Ok(()),
            "select" => self.show_demo(req.text.as_deref()).await,
            "connect" => self.show_demo(req.target.as_deref()).await,
            "language" | "indicator" => self.preference(&req.key, req.value),
            _ if self.state.session.status != "ready" => anyhow::bail!("AirPods disconnected"),
            "disconnect" => {
                self.reset("offline");
                for pair in &mut self.state.pairs {
                    pair.connected = false
                }
                Ok(())
            }
            _ => self.apply(req, None).await,
        }
    }

    fn check_target(&self, req: &Request) -> Result<()> {
        ensure!(req.target == self.state.current, "Device changed");
        Ok(())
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
                    change.context("System bus closed")?;
                    activate = false;
                }
                result = async {
                    if available {
                        self.watch(&session).await
                    } else {
                        self.without_bluez(&session, activate).await
                    }
                } => return result,
            }
        }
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

    async fn watch(&mut self, session: &bluer::Session) -> Result<()> {
        let mut catalog = Catalog::new(session);
        loop {
            let pairs = catalog.refresh().await?;
            if let Some(device) = self.use_pairs(pairs) {
                self.manage_link(device, &mut catalog).await?;
                continue;
            }
            self.publish()?;
            tokio::select! {
                _=catalog.changed()=>{},
                req=self.rx.recv()=>self.idle(req.context("Bus closed")?).await,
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
        self.state.current = chosen.map(|p| p.id.clone());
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

    async fn retry(&mut self) -> Result<()> {
        if let Ok(req) = timeout(Duration::from_secs(5), self.rx.recv()).await {
            self.idle(req.context("Bus closed")?).await;
        }
        Ok(())
    }

    async fn idle(&mut self, req: Request) {
        if req.reply.is_closed() {
            return;
        }
        let result = self.idle_request(&req).await;
        let _ = req.reply.send(result);
    }

    async fn idle_request(&mut self, req: &Request) -> Result<()> {
        self.check_target(req)?;
        match req.key.as_str() {
            "forget" => self.forget(req.text.as_deref()),
            "select" => self.select(req).await,
            "connect" if self.state.session.status == "offline" => {
                self.pair(req.target.as_deref())?.connect().await
            }
            "language" | "indicator" => self.preference(&req.key, req.value),
            "refresh" => Ok(()),
            _ => Err(anyhow::anyhow!("AirPods disconnected")),
        }
    }

    async fn manage_link(
        &mut self,
        device: bluer::Device,
        catalog: &mut Catalog<'_>,
    ) -> Result<()> {
        self.reset("sync");
        self.state.name = self.pair(self.state.current.as_deref())?.name.clone();
        self.publish()?;
        match self.connected(device, catalog).await {
            Ok(()) => {
                self.reset("starting");
                self.publish()
            }
            Err(e) => {
                eprintln!("AACP session ended: {e}");
                self.reset("unavailable");
                self.publish()?;
                self.retry().await
            }
        }
    }

    async fn connected(&mut self, device: bluer::Device, catalog: &mut Catalog<'_>) -> Result<()> {
        let events = device.events().await?;
        let disconnected = bluetooth::disconnected(
            events,
            async || Ok(device.is_connected().await? && device.is_paired().await?),
            async || device.events().await,
        );
        futures_util::pin_mut!(disconnected);
        if !device.is_connected().await? || !device.is_paired().await? {
            return Ok(());
        }
        let link = tokio::select! {
            _ = &mut disconnected => return Ok(()),
            result = timeout(Duration::from_secs(22), Link::open(device.clone())) => result??,
        };
        self.run_link(link, disconnected, catalog).await
    }

    async fn run_link(
        &mut self,
        link: Link,
        mut disconnected: impl Future<Output = ()> + Unpin,
        catalog: &mut Catalog<'_>,
    ) -> Result<()> {
        use futures_util::StreamExt;
        let updates = catalog.updates();
        futures_util::pin_mut!(updates);
        let mut frame = [0; 4096];
        self.conversation = Some(audio::Conversation::new(link.device.address()));
        let mut battery = crate::battery_provider::Provider::new(&link.device);
        let mut sink = audio::monitor(link.device.address());
        let mut deadline = Instant::now() + Duration::from_secs(12);
        let mut startup = Startup {
            allow_restore: self.restore.claim(
                self.state
                    .current
                    .as_deref()
                    .context("Device unavailable")?,
            ) && self.state.restore,
            ..Startup::default()
        };
        loop {
            tokio::select! {
                n = link.receive(&mut frame) => {
                    let size = match n {
                        Ok(size) => size,
                        Err(error) => return bluetooth::finish_after_read_error(error, &mut disconnected).await,
                    };
                    self.handle_frame(&link, &mut frame[..size], &mut startup).await?;
                }
                _ = tokio::time::sleep_until(startup.restore_at.unwrap_or(deadline)), if startup.restore_at.is_some() => {
                    startup.restore_at = None;
                    self.restore_listening(Some(&link)).await;
                    deadline = Instant::now() + Duration::from_secs(4);
                }
                Some(req) = self.rx.recv() => {
                    startup.allow_restore = false;
                    startup.restore_at = None;
                    if self.request(req, &link, &mut deadline).await? {return Ok(());}
                }
                _ = &mut disconnected => return Ok(()),
                Some(update) = updates.next() => {
                    if !self.state.update_pairs(update) {
                        return Ok(());
                    }
                }
                unavailable = battery.unavailable() => self.state.battery_unavailable = unavailable,
                result = sink.changed() => {
                    result.context("Audio monitor stopped")?;
                    self.sync_audio(sink.borrow_and_update().as_ref());
                }
                _ = tokio::time::sleep_until(deadline), if self.waiting() => self.state.session.expire()?,
            }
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
        let waiting_for_model = startup.allow_restore && self.state.session.device.model.is_none();
        self.report(link, data).await;
        if waiting_for_model && self.state.session.device.model.is_some() {
            startup.restore_at = Some(Instant::now() + Duration::from_secs(1));
        }
        Ok(())
    }

    fn waiting(&self) -> bool {
        self.state.session.pending.is_some() || self.state.session.status == "sync"
    }

    async fn request(&mut self, req: Request, link: &Link, deadline: &mut Instant) -> Result<bool> {
        if req.reply.is_closed() {
            return Ok(false);
        }
        let was_pending = self.state.session.pending.is_some();
        let result = self.link_request(&req, link).await;
        let quit = matches!(result, Ok(true));
        let result = result.map(|_| ());
        if result.is_ok()
            && matches!(
                (req.key.as_str(), req.value),
                ("duck", _) | ("conversation", 0)
            )
        {
            self.restore_volume().await;
        }
        if !was_pending && self.state.session.pending.is_some() {
            *deadline = Instant::now() + Duration::from_secs(4);
        }
        self.publish()?;
        let _ = req.reply.send(result);
        Ok(quit)
    }

    async fn link_request(&mut self, req: &Request, link: &Link) -> Result<bool> {
        self.check_target(req)?;
        if self.state.already_selected(req) {
            return Ok(false);
        }
        if req.key == "select" {
            self.select(req).await?;
            return Ok(true);
        }
        self.apply(req, Some(link)).await?;
        Ok(req.key == "disconnect")
    }

    async fn restore_volume(&self) {
        if let Some(worker) = &self.conversation {
            worker.limit(100, false).await
        }
    }

    async fn conversation_event(&self, frame: &[u8]) {
        if let Some(limit) = self
            .state
            .session
            .device
            .conversation(frame, self.state.duck)
            && let Some(worker) = &self.conversation
        {
            worker.limit(limit, frame.last() == Some(&1)).await;
            return;
        }
        if matches!(frame, [4, 0, 4, 0, 9, 0, 0x28, 2, _, _, _]) {
            self.restore_volume().await
        }
    }

    async fn report(&mut self, link: &Link, frame: &[u8]) {
        let device = &self.state.session.device;
        let address = link.device.address();
        let before = device.worn;
        self.conversation_event(frame).await;
        if let Some(press) = device.press(frame) {
            let _ = timeout(
                Duration::from_secs(2),
                self.playback.skip(self.bus, address, press),
            )
            .await;
            return;
        }
        let Some(event) = self.state.session.report(frame) else {
            return;
        };
        if frame.starts_with(&[4, 0, 4, 0, 0x1d, 0])
            && let Some(alias) = &self.state.session.device.details.alias
        {
            self.state.name.clone_from(alias);
        }
        if event.connected {
            self.on_ready(link).await;
        }
        if let Some(level) = event.low_charge {
            tokio::spawn(audio::notify(self.state.language, Some(level)));
        }
        let worn = self.state.session.device.worn;
        if let Some(change) = audio::Wear::change(before, worn, event.pause, self.state.resume) {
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

    fn sync_audio(&mut self, sink: Option<&Sink>) {
        self.state.default_output = sink.is_some_and(|s| s.default_output);
        self.state.volume = sink.map(|s| s.volume);
        self.state.muted = sink.is_some_and(|s| s.muted);
        self.state.codec = sink.map(|s| s.codec.clone()).unwrap_or_default();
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
        ensure!(
            self.state.session.status == "ready" || req.key == "disconnect",
            "Controls unavailable"
        );
        match (req.key.as_str(), link) {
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
                | "autoConnect" | "restore" | "language" | "resume" | "duck" | "indicator",
                _,
            ) => self.preference(&req.key, req.value),
            ("disconnect", Some(link)) => {
                timeout(Duration::from_secs(7), link.device.disconnect())
                    .await?
                    .context("Could not disconnect")?;
                self.nearby.inhibit(link.device.address());
                Ok(())
            }
            (key @ ("volume" | "mute" | "output"), audio) => match audio {
                Some(link) => self.change_audio(req, link).await,
                None => self.state.demo_audio(key, req.value),
            },
            ("rename", _) => {
                self.rename(req.text.as_deref().context("Invalid value")?, link)
                    .await
            }
            _ => self.control(&req.key, req.value, link).await,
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
                self.state.session.error.clear();
                return Ok(());
            }
            ensure!(
                self.state.session.pending.is_none(),
                "Listening mode change in progress"
            );
        }
        if let Some(link) = link {
            link.send(&frame).await.context("Could not send command")?;
        }
        if link.is_some() || key == "stem" {
            self.state.session.sent(key, value);
        } else {
            self.state.session.report(&frame);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
