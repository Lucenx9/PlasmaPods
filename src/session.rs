use crate::ipc::{Published, Request};
use anyhow::{Context, Result};
use plasmapods::audio::{self, Sink};
use plasmapods::{Model, Session};
use serde::Serialize;
use tokio::sync::{mpsc, watch};

#[derive(Default, Serialize)]
struct State {
    demo: bool,
    #[serde(flatten)]
    session: Session,
    name: String,
    modes: Vec<u8>,
    muted: bool,
    volume: Option<u8>,
    codec: String,
    popup: bool,
    resume: bool,
    duck: u8,
    language: u8,
}

impl State {
    fn publish(&mut self, tx: &watch::Sender<Published>) -> Result<()> {
        self.modes = self.session.device.available_modes();
        let next = Published {
            json: serde_json::to_string(self)?,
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
        ] {
            if let Some(frame) = self.session.device.command(key, value) {
                self.session.device.receive(&frame);
            }
        }
    }
}
use crate::bluetooth::{self, Found, Link};
use anyhow::ensure;
use tokio::time::{Duration, Instant, timeout};

pub async fn run(
    demo: Option<Model>,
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
        playback: Default::default(),
        conversation: None,
    };
    if let Some(model) = demo {
        return app.demo(model).await;
    }
    app.load_preferences();
    loop {
        if let Err(e) = app.monitor_bluez().await {
            eprintln!("BlueZ unavailable: {e}");
        }
        app.reset("radio");
        app.publish()?;
        app.retry().await?;
    }
}

struct App<'a> {
    state: State,
    tx: watch::Sender<Published>,
    rx: mpsc::Receiver<Request>,
    bus: &'a zbus::Connection,
    playback: audio::Playback,
    conversation: Option<audio::Conversation>,
    last_notice: Option<(bluer::Address, Instant)>,
}
impl App<'_> {
    fn publish(&mut self) -> Result<()> {
        self.state.publish(&self.tx)
    }
    fn reset(&mut self, status: &'static str) {
        self.playback = Default::default();
        self.conversation = None;
        self.state = State {
            demo: self.state.demo,
            session: Session::new(status, self.state.session.pause),
            popup: self.state.popup,
            language: self.state.language,
            resume: self.state.resume,
            duck: self.state.duck,
            ..Default::default()
        };
    }
    async fn demo(&mut self, model: Model) -> Result<()> {
        self.state.session.pause = true;
        self.state.simulate(model);
        self.publish()?;
        while let Some(req) = self.rx.recv().await {
            let result = match req.key.as_str() {
                "language" => self.preference(&req.key, req.value),
                _ if self.state.session.status != "ready" && req.key != "connect" => {
                    Err(anyhow::anyhow!("AirPods disconnected"))
                }
                "disconnect" => {
                    self.reset("offline");
                    Ok(())
                }
                "connect" => {
                    self.state.simulate(model);
                    Ok(())
                }
                "volume" if req.value <= 100 => {
                    self.state.volume = Some(req.value);
                    Ok(())
                }
                "mute" if req.value <= 1 => {
                    self.state.muted = req.value == 1;
                    Ok(())
                }
                _ => self.apply(&req, None).await,
            };
            self.publish()?;
            let _ = req.reply.send(result);
        }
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
            self.idle(req, None).await;
        }
    }

    async fn watch(&mut self, session: &bluer::Session) -> Result<()> {
        use futures_util::StreamExt;
        loop {
            let (found, mut changes) =
                timeout(Duration::from_secs(5), bluetooth::discover(session)).await??;
            if let Found::Connected(device) = found {
                drop(changes);
                self.manage_link(device).await?;
                continue;
            }
            let paired = self.offline(found).await;
            self.publish()?;
            tokio::select! {
                _ = changes.next() => {},
                req = self.rx.recv() => self.idle(req.context("Bus closed")?,paired).await,
            }
        }
    }

    async fn offline(&mut self, found: Found) -> Option<bluer::Device> {
        match found {
            Found::Paired(device) => {
                self.reset("offline");
                self.state.name = device.alias().await.unwrap_or_default();
                return Some(device);
            }
            Found::Multiple => self.reset("multiple"),
            Found::Unpaired => self.reset("unpaired"),
            _ => self.reset("radio"),
        }
        None
    }

    async fn retry(&mut self) -> Result<()> {
        if let Ok(req) = timeout(Duration::from_secs(5), self.rx.recv()).await {
            self.idle(req.context("Bus closed")?, None).await;
        }
        Ok(())
    }

    async fn idle(&mut self, req: Request, paired: Option<bluer::Device>) {
        if req.reply.is_closed() {
            return;
        }
        let result = match (req.key.as_str(), paired) {
            ("connect", Some(device)) => timeout(Duration::from_secs(9), device.connect())
                .await
                .context("Connection timed out")
                .and_then(|r| r.context("Bluetooth connection failed")),
            ("language", _) => self.preference(&req.key, req.value),
            ("refresh", _) => Ok(()),
            _ => Err(anyhow::anyhow!("AirPods disconnected")),
        };
        let _ = req.reply.send(result);
    }
    async fn manage_link(&mut self, device: bluer::Device) -> Result<()> {
        self.reset("sync");
        self.state.name = device.alias().await.unwrap_or_default();
        self.publish()?;
        match self.connected(device).await {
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

    async fn connected(&mut self, device: bluer::Device) -> Result<()> {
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
        self.run_link(link, disconnected).await
    }

    async fn run_link(
        &mut self,
        link: Link,
        mut disconnected: impl Future<Output = ()> + Unpin,
    ) -> Result<()> {
        let mut frame = [0; 4096];
        self.conversation = Some(audio::Conversation::new(link.device.address()));
        let mut sink = audio::monitor(link.device.address());
        let mut deadline = Instant::now() + Duration::from_secs(12);
        let mut subscribed = false;
        loop {
            tokio::select! {
                n = link.receive(&mut frame) => {
                    let size = match n {
                        Ok(size) => size,
                        Err(error) => return bluetooth::finish_after_read_error(error, &mut disconnected).await,
                    };
                    let data = &frame[..size];
                    if !subscribed && data.starts_with(&[1, 0, 4, 0]) {
                        subscribed = true;
                        link.subscribe().await?;
                    }
                    self.report(&link, data).await;
                }
                Some(req) = self.rx.recv() => {
                    if self.request(req, &link, &mut deadline).await? {return Ok(());}
                }
                _ = &mut disconnected => return Ok(()),
                result = sink.changed() => {
                    result.context("Audio monitor stopped")?;
                    self.sync_audio(sink.borrow_and_update().as_ref());
                }
                _ = tokio::time::sleep_until(deadline), if self.waiting() => self.state.session.expire()?,
            }
            self.publish()?;
        }
    }

    fn waiting(&self) -> bool {
        self.state.session.pending.is_some() || self.state.session.status == "sync"
    }

    async fn request(&mut self, req: Request, link: &Link, deadline: &mut Instant) -> Result<bool> {
        if req.reply.is_closed() {
            return Ok(false);
        }
        let was_pending = self.state.session.pending.is_some();
        let result = self.apply(&req, Some(link)).await;
        if result.is_ok()
            && matches!(
                (req.key.as_str(), req.value),
                ("duck", _) | ("conversation", 0)
            )
        {
            self.restore_volume().await;
        }
        let quit = result.is_ok() && req.key == "disconnect";
        if !was_pending && self.state.session.pending.is_some() {
            *deadline = Instant::now() + Duration::from_secs(4);
        }
        self.publish()?;
        let _ = req.reply.send(result);
        Ok(quit)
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
        if event.connected && self.state.popup {
            self.notify_once(link.device.address());
        }
        let worn = self.state.session.device.worn;
        if let Some(change) = audio::Wear::change(before, worn, event.pause, self.state.resume) {
            let action = self.playback.wear(self.bus, address, change);
            let _ = timeout(Duration::from_secs(2), action).await;
        }
    }
    fn notify_once(&mut self, address: bluer::Address) {
        if self.last_notice.is_some_and(|(previous, time)| {
            previous == address && time.elapsed() < Duration::from_secs(30)
        }) {
            return;
        }
        self.last_notice = Some((address, Instant::now()));
        tokio::spawn(audio::notify(self.state.language));
    }

    fn sync_audio(&mut self, sink: Option<&Sink>) {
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
        self.sync_audio(Sink::find(address).await.ok().as_ref());
        Ok(())
    }
    async fn apply(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        ensure!(
            self.state.session.status == "ready" || req.key == "disconnect",
            "Controls unavailable"
        );
        match (req.key.as_str(), link) {
            ("pause" | "popup" | "language" | "resume" | "duck", _) => {
                self.preference(&req.key, req.value)
            }
            ("disconnect", Some(link)) => timeout(Duration::from_secs(7), link.device.disconnect())
                .await?
                .context("Could not disconnect"),
            ("volume" | "mute", Some(link)) => self.change_audio(req, link).await,
            ("rename", _) => {
                let name = req.name.as_deref().context("Invalid value")?;
                let packet = self
                    .state
                    .session
                    .device
                    .rename(name)
                    .context("Invalid AirPods name")?;
                if let Some(link) = link {
                    link.send(&packet).await.context("Could not send command")?;
                } else {
                    self.state.name = name.to_owned();
                }
                Ok(())
            }
            _ => self.control(req, link).await,
        }
    }

    async fn control(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        let key = req.key.as_str();
        let frame = self
            .state
            .session
            .device
            .command(key, req.value)
            .context("Command unavailable")?;
        if key == "mode" {
            if !self.state.session.needs_mode(req.value) {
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
            self.state.session.sent(key, req.value);
        } else {
            self.state.session.report(&frame);
        }
        Ok(())
    }
}

fn config() -> Result<std::path::PathBuf> {
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")));
    Ok(root
        .context("Settings unavailable")?
        .join("plasmapods/preferences.json"))
}
// Serde also accepts the original two-element [pause, popup] array.
#[derive(Serialize, serde::Deserialize)]
struct Preferences {
    pause: bool,
    popup: bool,
    #[serde(default)]
    language: u8,
    #[serde(default)]
    resume: bool,
    #[serde(default)]
    duck: u8,
}

impl App<'_> {
    fn apply_preferences(&mut self, prefs: Preferences) {
        self.state.session.pause = prefs.pause;
        self.state.popup = prefs.popup;
        self.state.language = prefs.language;
        self.state.resume = prefs.resume && prefs.pause;
        if !self.state.resume {
            self.playback.cancel_resume()
        }
        self.state.duck = prefs.duck.min(99);
    }

    fn load_preferences(&mut self) {
        if let Ok(prefs) = Preferences::load() {
            self.apply_preferences(prefs);
        }
    }

    fn preference(&mut self, key: &str, v: u8) -> Result<()> {
        let mut prefs = Preferences {
            pause: self.state.session.pause,
            popup: self.state.popup,
            language: self.state.language,
            resume: self.state.resume,
            duck: self.state.duck,
        };
        if key == "duck" {
            ensure!(
                self.state.session.device.supports("conversation"),
                "Command unavailable"
            );
        }
        prefs.update(key, v)?;
        if !self.state.demo {
            prefs.save().context("Could not save settings")?;
        }
        self.apply_preferences(prefs);
        Ok(())
    }
}

impl Preferences {
    fn update(&mut self, key: &str, v: u8) -> Result<()> {
        match key {
            "language" if v <= 2 => self.language = v,
            "pause" if v <= 1 => {
                self.pause = v == 1;
                self.resume &= self.pause;
            }
            "resume" if v <= 1 && self.pause => self.resume = v == 1,
            "duck" if v < 100 => self.duck = v,
            "popup" if v <= 1 => self.popup = v == 1,
            _ => anyhow::bail!("Invalid value"),
        }
        Ok(())
    }
    fn load() -> Result<Self> {
        let data = std::fs::read(config()?)?;
        let mut prefs: Self = serde_json::from_slice(&data)?;
        if prefs.language > 2 {
            prefs.language = 0;
        }
        Ok(prefs)
    }

    fn save(&self) -> Result<()> {
        let path = config()?;
        std::fs::create_dir_all(path.parent().context("Invalid path")?)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }
}
