use anyhow::{Context, Result};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::mpsc,
};
use zbus::connection::Builder;

pub struct Desktop {
    pub entry: &'static str,
}
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Desktop {
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        self.entry
    }
}

pub struct Transport {
    pub delay_confirmation: AtomicBool,
    pub invalidate_on_pause: bool,
    on_status: fn(),
    calls: mpsc::Sender<&'static str>,
    pub playing: bool,
    pub track: Option<&'static str>,
    pub metadata_error: bool,
    accepts_pause: bool,
}
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Transport {
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        (self.on_status)();
        if self.playing || self.delay_confirmation.swap(false, Ordering::Relaxed) {
            "Playing"
        } else {
            "Paused"
        }
    }
    #[zbus(property)]
    fn metadata(&self) -> zbus::fdo::Result<std::collections::HashMap<&str, zbus::Variant<'_>>> {
        if self.metadata_error {
            return Err(zbus::fdo::Error::Failed("Metadata unavailable".into()));
        }
        Ok(self
            .track
            .into_iter()
            .map(|id| {
                let path = zbus::ObjectPath::try_from(id).unwrap();
                ("mpris:trackid", zbus::Variant::ObjectPath(path))
            })
            .collect())
    }
    async fn pause(
        &mut self,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) {
        self.playing = !self.accepts_pause;
        // In the delayed case the first read still returns Playing and no signal is sent.
        if !self.delay_confirmation.load(Ordering::Relaxed) {
            if self.invalidate_on_pause {
                zbus::fdo::Properties::properties_changed(
                    &emitter,
                    "org.mpris.MediaPlayer2.Player".try_into().unwrap(),
                    Default::default(),
                    vec!["PlaybackStatus"].into(),
                )
                .await
                .unwrap();
            } else {
                self.playback_status_changed(&emitter).await.unwrap();
            }
        }
        self.calls.send("Pause").await.unwrap();
    }
    async fn play(
        &mut self,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) {
        self.playing = true;
        self.playback_status_changed(&emitter).await.unwrap();
        self.calls.send("Play").await.unwrap();
    }
    async fn previous(&self) {
        self.calls.send("Previous").await.unwrap();
    }
    async fn next(&self) {
        self.calls.send("Next").await.unwrap();
    }
}

pub async fn setup(
    accepts_pause: bool,
) -> Result<(
    tokio::process::Child,
    zbus::Connection,
    zbus::Connection,
    mpsc::Receiver<&'static str>,
)> {
    setup_with_status(accepts_pause, || {}).await
}

pub async fn setup_with_status(
    accepts_pause: bool,
    on_status: fn(),
) -> Result<(
    tokio::process::Child,
    zbus::Connection,
    zbus::Connection,
    mpsc::Receiver<&'static str>,
)> {
    let mut daemon = Command::new("/usr/bin/dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let address = BufReader::new(daemon.stdout.take().unwrap())
        .lines()
        .next_line()
        .await?
        .context("bus")?;
    let path = "/org/mpris/MediaPlayer2";
    let (tx, rx) = mpsc::channel(1);
    let player = Builder::address(address.as_str())
        .name("org.mpris.MediaPlayer2.Example")
        .serve_at(
            path,
            Desktop {
                entry: "com.example.Music",
            },
        )
        .serve_at(
            path,
            Transport {
                delay_confirmation: AtomicBool::new(false),
                invalidate_on_pause: false,
                on_status,
                calls: tx,
                playing: true,
                track: None,
                metadata_error: false,
                accepts_pause,
            },
        )
        .build()
        .await?;
    player
        .request_name("org.mpris.MediaPlayer2.Example.instance1")
        .await?;
    let client = Builder::address(address.as_str()).build().await?;
    Ok((daemon, player, client, rx))
}
