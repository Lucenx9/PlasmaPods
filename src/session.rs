use crate::ipc::Request;
use anyhow::{Context, Result};
use plasmapods::Session;
use plasmapods::audio::{self, Sink};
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
}

impl State {
    fn publish(&mut self, tx: &watch::Sender<String>) -> Result<()> {
        self.modes = self.session.device.available_modes();
        let next = serde_json::to_string(self)?;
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
    fn simulate(&mut self) {
        self.demo = true;
        self.session.status = "ready";
        self.name = "AirPods Pro 2".into();
        self.volume = Some(62);
        self.codec = "AAC".into();
        self.session.device.receive(&[
            4, 0, 4, 0, 4, 0, 3, 4, 1, 86, 2, 0, 2, 1, 92, 2, 0, 8, 1, 64, 1, 0,
        ]);
        self.session.device.receive(&[4, 0, 4, 0, 6, 0, 0, 0]);
        for (key, value) in [
            ("mode", 4),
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
    demo: bool,
    tx: watch::Sender<String>,
    rx: mpsc::Receiver<Request>,
    bus: &zbus::Connection,
) -> Result<()> {
    let mut app = App {
        state: State {
            demo,
            session: Session::new("starting", false),
            popup: true,
            ..State::default()
        },
        tx,
        rx,
        bus,
        last_notice: None,
    };
    if demo {
        return app.demo().await;
    }
    app.load_preferences();
    loop {
        if let Ok(Ok(session)) = timeout(Duration::from_secs(5), bluer::Session::new()).await
            && let Err(e) = app.watch(&session).await
        {
            eprintln!("BlueZ non disponibile: {e}");
        }
        app.reset("radio");
        app.publish()?;
        app.retry().await?;
    }
}

struct App<'a> {
    state: State,
    tx: watch::Sender<String>,
    rx: mpsc::Receiver<Request>,
    bus: &'a zbus::Connection,
    last_notice: Option<(bluer::Address, Instant)>,
}
impl App<'_> {
    fn publish(&mut self) -> Result<()> {
        self.state.publish(&self.tx)
    }
    fn reset(&mut self, status: &'static str) {
        self.state = State {
            demo: self.state.demo,
            session: Session::new(status, self.state.session.pause),
            popup: self.state.popup,
            ..Default::default()
        };
    }
    async fn demo(&mut self) -> Result<()> {
        self.state.session.pause = true;
        self.state.simulate();
        self.publish()?;
        while let Some(req) = self.rx.recv().await {
            let result = match req.key.as_str() {
                _ if self.state.session.status != "ready" && req.key != "connect" => {
                    Err(anyhow::anyhow!("AirPods non connesse"))
                }
                "disconnect" => {
                    self.reset("offline");
                    Ok(())
                }
                "connect" => {
                    self.state.simulate();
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
                req = self.rx.recv() => Self::idle(req.context("Bus chiuso")?,paired).await,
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
            Self::idle(req.context("Bus chiuso")?, None).await;
        }
        Ok(())
    }

    async fn idle(req: Request, paired: Option<bluer::Device>) {
        if req.reply.is_closed() {
            return;
        }
        let result = match (req.key.as_str(), paired) {
            ("connect", Some(device)) => timeout(Duration::from_secs(9), device.connect())
                .await
                .context("Connessione scaduta")
                .and_then(|r| r.context("Connessione Bluetooth fallita")),
            ("refresh", _) => Ok(()),
            _ => Err(anyhow::anyhow!("AirPods non connesse")),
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
                eprintln!("Sessione AACP terminata: {e}");
                self.reset("unavailable");
                self.publish()?;
                self.retry().await
            }
        }
    }

    async fn connected(&mut self, device: bluer::Device) -> Result<()> {
        use bluer::{DeviceEvent, DeviceProperty};
        use futures_util::StreamExt;
        let disconnected = device.events().await?.filter(|event| {
            std::future::ready(matches!(
                event,
                DeviceEvent::PropertyChanged(
                    DeviceProperty::Connected(false) | DeviceProperty::Paired(false)
                )
            ))
        });
        futures_util::pin_mut!(disconnected);
        if !device.is_connected().await? || !device.is_paired().await? {
            return Ok(());
        }
        let link = tokio::select! {
            _ = disconnected.next() => return Ok(()),
            result = timeout(Duration::from_secs(22), Link::open(device)) => result??,
        };
        let mut frame = [0; 4096];
        let mut sink = audio::monitor(link.device.address());
        let mut deadline = Instant::now() + Duration::from_secs(12);
        let mut subscribed = false;
        loop {
            tokio::select! {
                n = link.receive(&mut frame) => {
                    let data = &frame[..n?];
                    if !subscribed && data.starts_with(&[1, 0, 4, 0]) {
                        subscribed = true;
                        link.subscribe().await?;
                    }
                    self.report(&link, data).await;
                }
                Some(req) = self.rx.recv() => {
                    if self.request(req, &link, &mut deadline).await? {return Ok(());}
                }
                _ = disconnected.next() => return Ok(()),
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
        let quit = result.is_ok() && req.key == "disconnect";
        if !was_pending && self.state.session.pending.is_some() {
            *deadline = Instant::now() + Duration::from_secs(4);
        }
        self.publish()?;
        let _ = req.reply.send(result);
        Ok(quit)
    }

    async fn report(&mut self, link: &Link, frame: &[u8]) {
        let Some(event) = self.state.session.report(frame) else {
            return;
        };
        if event.connected && self.state.popup {
            self.notify_once(link.device.address());
        }
        if event.pause {
            let _ = timeout(Duration::from_secs(2), self.pause_if_active(link)).await;
        }
    }
    fn notify_once(&mut self, address: bluer::Address) {
        if self.last_notice.is_some_and(|(previous, time)| {
            previous == address && time.elapsed() < Duration::from_secs(30)
        }) {
            return;
        }
        self.last_notice = Some((address, Instant::now()));
        tokio::spawn(audio::notify());
    }

    async fn pause_if_active(&self, link: &Link) -> Result<()> {
        let sink = Sink::find(link.device.address()).await?;
        audio::pause(self.bus, &sink).await
    }
    fn sync_audio(&mut self, sink: Option<&Sink>) {
        self.state.volume = sink.map(|s| s.volume);
        self.state.muted = sink.is_some_and(|s| s.muted);
        self.state.codec = sink.map(|s| s.codec.clone()).unwrap_or_default();
    }

    async fn apply(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        ensure!(
            self.state.session.status == "ready" || req.key == "disconnect",
            "Controlli non disponibili"
        );
        match (req.key.as_str(), link) {
            ("pause" | "popup", _) => self.preference(&req.key, req.value),
            ("disconnect", Some(link)) => timeout(Duration::from_secs(7), link.device.disconnect())
                .await?
                .context("Disconnessione fallita"),
            ("volume" | "mute", Some(link)) => {
                let address = link.device.address();
                Sink::find(address).await?.set(&req.key, req.value).await?;
                self.sync_audio(Sink::find(address).await.ok().as_ref());
                Ok(())
            }
            _ => self.control(req, link).await,
        }
    }

    async fn control(&mut self, req: &Request, link: Option<&Link>) -> Result<()> {
        let key = req.key.as_str();
        if key == "mode" {
            if !self.state.session.needs_mode(req.value) {
                self.state.session.error.clear();
                return Ok(());
            }
            ensure!(
                self.state.session.pending.is_none(),
                "Cambio modalità in corso"
            );
        }
        let frame = self
            .state
            .session
            .device
            .command(key, req.value)
            .context("Comando non disponibile")?;
        if let Some(link) = link {
            link.send(&frame).await.context("Invio fallito")?;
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
        .context("Configurazione non disponibile")?
        .join("plasmapods/preferences.json"))
}
impl App<'_> {
    fn load_preferences(&mut self) {
        if let Ok(path) = config()
            && let Ok(data) = std::fs::read(path)
            && let Ok([pause, popup]) = serde_json::from_slice::<[bool; 2]>(&data)
        {
            self.state.session.pause = pause;
            self.state.popup = popup;
        }
    }
    fn preference(&mut self, key: &str, v: u8) -> Result<()> {
        ensure!(v <= 1, "Valore non valido");
        let mut prefs = [self.state.session.pause, self.state.popup];
        prefs[usize::from(key == "popup")] = v == 1;
        if !self.state.demo {
            let path = config()?;
            std::fs::create_dir_all(path.parent().context("Percorso non valido")?)?;
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_vec(&prefs)?)?;
            std::fs::rename(tmp, path)?;
        }
        [self.state.session.pause, self.state.popup] = prefs;
        Ok(())
    }
}
