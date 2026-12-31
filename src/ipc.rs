use crate::session::shortcuts::LastShortcut;
use anyhow::Result;
use std::sync::Arc;
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    time::{Duration, Instant, timeout},
};
use zbus::{connection::Builder, fdo};

const NAME: &str = "io.github.Lucenx9.PlasmaPods";
#[derive(Default, PartialEq)]
pub struct Published {
    pub json: String,
    pub current: Option<String>,
    pub serials: [Option<String>; 3],
}

pub struct Request {
    // Reading ahead while BlueZ is busy must not free a place for a ninth queued command.
    pub queue_slot: Option<OwnedSemaphorePermit>,
    pub target: Option<String>,
    pub text: Option<String>,
    pub key: String,
    pub value: u8,
    pub reply: oneshot::Sender<Result<u64>>,
}
struct Interface {
    slots: Arc<Semaphore>,
    state: watch::Receiver<Published>,
    actions: mpsc::Sender<Request>,
    shortcut: std::sync::Mutex<LastShortcut>,
}

#[zbus::interface(name = "io.github.Lucenx9.PlasmaPods")]
impl Interface {
    // Plasma 6.3 has asyncCall but no DBus.Properties. Wait returns immediately
    // on a change and renews before Qt's default 25-second D-Bus deadline.
    async fn wait(&self, previous: &str) -> String {
        let mut state = self.state.clone();
        let same = state.borrow_and_update().json.as_str() == previous;
        if same {
            let _ = timeout(Duration::from_secs(18), state.changed()).await;
        }
        state.borrow().json.clone()
    }

    fn serial_numbers(&self) -> String {
        serde_json::to_string(&self.state.borrow().serials).unwrap_or_default()
    }

    async fn set(&self, key: &str, value: &str) -> fdo::Result<String> {
        let current = self.state.borrow().current.clone();
        // The desktop shortcuts use Set. The widget and the CLI name their pair with SetFor.
        let held = self
            .shortcut
            .lock()
            .is_ok_and(|mut last| last.repeats(key, current.as_deref(), Instant::now()));
        if held {
            return Err(fdo::Error::Failed("Command unavailable".into()));
        }
        self.send(current, key, value).await
    }

    async fn set_for(&self, pair: &str, key: &str, value: &str) -> fdo::Result<String> {
        if key == "connectionShown" {
            let at = value.parse();
            crate::session::connection_shown(
                at.map_err(|_| fdo::Error::InvalidArgs("Invalid value".into()))?,
            );
            return Ok("ok".into());
        }
        self.send(Some(pair.into()), key, value).await
    }
}

impl Interface {
    async fn send(&self, target: Option<String>, key: &str, value: &str) -> fdo::Result<String> {
        let text = matches!(
            key,
            "rename" | "select" | "forget" | "forgetPair" | "retryKeys" | "profileRule" | "demoApp"
        )
        .then(|| value.trim().to_owned());
        let value = if text.is_some() {
            0
        } else {
            value
                .parse()
                .map_err(|_| fdo::Error::InvalidArgs("Invalid value".into()))?
        };
        let (reply, rx) = oneshot::channel();
        let busy = || fdo::Error::Failed("Service busy".into());
        let slot = self.slots.clone().try_acquire_owned().map_err(|_| busy())?;
        self.actions
            .try_send(Request {
                queue_slot: Some(slot),
                target,
                text,
                key: key.into(),
                value,
                reply,
            })
            .map_err(|_| busy())?;
        let result = timeout(Duration::from_secs(12), rx)
            .await
            .map_err(|_| fdo::Error::TimedOut("No response".into()))?;
        let revision = result
            .map_err(|_| fdo::Error::Failed("Session ended".into()))?
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok(revision.to_string())
    }
}
pub async fn serve(
    state: watch::Receiver<Published>,
    actions: mpsc::Sender<Request>,
    demo: bool,
) -> Result<zbus::Connection> {
    let conn = Builder::session()
        .serve_at(
            "/PlasmaPods",
            Interface {
                state,
                slots: Arc::new(Semaphore::new(actions.max_capacity())),
                actions,
                shortcut: Default::default(),
            },
        )
        .serve_at("/PlasmaPods", crate::updates::Updates::new(demo))
        .build()
        .await?;
    conn.request_name_with_flags(NAME, fdo::RequestNameFlags::DO_NOT_QUEUE)
        .await?;
    Ok(conn)
}

#[cfg(test)]
mod tests;
