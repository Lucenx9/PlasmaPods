use crate::ipc::Request;
use anyhow::{Context, Result};
use plasmapods::Device;
use plasmapods::audio::{self, Sink};
use serde::Serialize;
use tokio::sync::{mpsc, watch};

#[derive(Default, Serialize)]
struct State {
    demo: bool,
    status: &'static str,
    name: String,
    device: Device,
    modes: Vec<u8>,
    muted: bool,
    pending: Option<u8>,
    error: String,
    volume: Option<u8>,
    codec: String,
    pause: bool,
    popup: bool,
}

impl State {
    fn publish(&mut self, tx: &watch::Sender<String>) -> Result<()> {
        self.modes = self.device.available_modes();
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
        self.status = "ready";
        self.name = "AirPods Pro 2".into();
        self.volume = Some(62);
        self.codec = "AAC".into();
        self.device.receive(&[
            4, 0, 4, 0, 4, 0, 3, 4, 1, 86, 2, 0, 2, 1, 92, 2, 0, 8, 1, 64, 1, 0,
        ]);
        self.device.receive(&[4, 0, 4, 0, 6, 0, 0, 0]);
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
            if let Some(frame) = self.device.command(key, value) {
                self.device.receive(&frame);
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
            status: "starting",
            popup: true,
            ..State::default()
        },
        tx,
        rx,
        bus,
    };
    if demo {
        return app.demo().await;
    }
    app.load_preferences();
    loop {
        app.reset("starting");
        let found = timeout(Duration::from_secs(5), bluetooth::discover()).await;
        let paired = match found {
            Ok(Ok(Found::Connected(device))) => {
                app.state.name = device.alias().await.unwrap_or_default();
                if let Err(e) = app.connected(device).await {
                    eprintln!("Sessione AACP terminata: {e}");
                }
                app.reset("unavailable");
                None
            }
            Ok(Ok(Found::Paired(device))) => {
                app.state.name = device.alias().await.unwrap_or_default();
                app.state.status = "offline";
                Some(device)
            }
            Ok(Ok(Found::Unpaired)) => {
                app.state.status = "unpaired";
                None
            }
            _ => {
                app.state.status = "radio";
                None
            }
        };
        app.publish()?;
        app.idle(paired).await?;
    }
}

struct App<'a> {
    state: State,
    tx: watch::Sender<String>,
    rx: mpsc::Receiver<Request>,
    bus: &'a zbus::Connection,
}
impl App<'_> {
    fn publish(&mut self) -> Result<()> {
        self.state.publish(&self.tx)
    }
    fn reset(&mut self, status: &'static str) {
        self.state = State {
            demo: self.state.demo,
            pause: self.state.pause,
            popup: self.state.popup,
            status,
            ..Default::default()
        };
    }
    async fn demo(&mut self) -> Result<()> {
        self.state.pause = true;
        self.state.simulate();
        self.publish()?;
        while let Some(req) = self.rx.recv().await {
            let result = match req.key.as_str() {
                _ if self.state.status != "ready" && req.key != "connect" => {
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
    async fn idle(&mut self, paired: Option<bluer::Device>) -> Result<()> {
        let Ok(Some(req)) = timeout(Duration::from_secs(5), self.rx.recv()).await else {
            return Ok(());
        };
        let result = match (req.key.as_str(), paired) {
            ("connect", Some(device)) => timeout(Duration::from_secs(9), device.connect())
                .await
                .context("Connessione scaduta")
                .and_then(|r| r.context("Connessione Bluetooth fallita")),
            ("refresh", _) => Ok(()),
            _ => Err(anyhow::anyhow!("AirPods non connesse")),
        };
        let _ = req.reply.send(result);
        Ok(())
    }
    async fn connected(&mut self, device: bluer::Device) -> Result<()> {
        self.state.status = "sync";
        self.publish()?;
        let link = timeout(Duration::from_secs(8), Link::open(device)).await??;
        let mut frame = [0; 4096];
        let mut sink = audio::monitor(link.device.address());
        let events = link.device.events().await?;
        futures_util::pin_mut!(events);
        use futures_util::StreamExt;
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
                event = events.next() => {
                    use bluer::{DeviceEvent, DeviceProperty};
                    match event {
                        None | Some(DeviceEvent::PropertyChanged(DeviceProperty::Connected(false))) => return Ok(()),
                        _ => continue,
                    }
                }
                result = sink.changed() => {
                    result.context("Audio monitor stopped")?;
                    self.sync_audio(sink.borrow_and_update().as_ref());
                }
                _ = tokio::time::sleep_until(deadline), if self.waiting() => self.expire()?,
            }
            self.publish()?;
        }
    }

    fn waiting(&self) -> bool {
        self.state.pending.is_some() || self.state.status == "sync"
    }

    fn expire(&mut self) -> Result<()> {
        ensure!(self.state.status != "sync", "Nessuna risposta AACP");
        self.state.pending = None;
        self.state.error = "Modalità non confermata dalle cuffie".into();
        Ok(())
    }

    async fn request(&mut self, req: Request, link: &Link, deadline: &mut Instant) -> Result<bool> {
        if req.reply.is_closed() {
            return Ok(false);
        }
        let result = self.apply(&req, Some(link)).await;
        let quit = result.is_ok() && req.key == "disconnect";
        if result.is_ok() && req.key == "mode" {
            *deadline = Instant::now() + Duration::from_secs(4);
        }
        self.publish()?;
        let _ = req.reply.send(result);
        Ok(quit)
    }

    async fn report(&mut self, link: &Link, frame: &[u8]) {
        let before = self.state.device.worn;
        if !self.state.device.receive(frame) {
            return;
        }
        if self.state.status == "sync" {
            self.state.status = "ready";
            if self.state.popup {
                tokio::spawn(audio::notify());
            }
        }
        if self.state.pending == self.state.device.settings.get("mode").copied() {
            self.state.pending = None;
        }
        if self.state.pause && before > self.state.device.worn {
            let _ = timeout(Duration::from_secs(2), self.pause_if_active(link)).await;
        }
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
            self.state.status == "ready" || req.key == "disconnect",
            "Controlli non disponibili"
        );
        self.state.error.clear();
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
        let frame = self
            .state
            .device
            .command(key, req.value)
            .context("Comando non disponibile")?;
        if let Some(link) = link {
            link.send(&frame).await.context("Invio fallito")?;
            if key == "mode" {
                self.state.pending = Some(req.value);
            } else {
                self.state.device.mark_sent(key, req.value);
            }
        } else {
            self.state.device.receive(&frame);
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
            self.state.pause = pause;
            self.state.popup = popup;
        }
    }
    fn preference(&mut self, key: &str, v: u8) -> Result<()> {
        ensure!(v <= 1, "Valore non valido");
        let mut prefs = [self.state.pause, self.state.popup];
        prefs[usize::from(key == "popup")] = v == 1;
        if !self.state.demo {
            let path = config()?;
            std::fs::create_dir_all(path.parent().context("Percorso non valido")?)?;
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_vec(&prefs)?)?;
            std::fs::rename(tmp, path)?;
        }
        [self.state.pause, self.state.popup] = prefs;
        Ok(())
    }
}
