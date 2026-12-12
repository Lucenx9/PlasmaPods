use anyhow::Result;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Duration, timeout},
};
use zbus::{connection::Builder, fdo};

const NAME: &str = "io.github.Lucenx9.PlasmaPods";
#[derive(Default, PartialEq)]
pub struct Published {
    pub json: String,
    pub serials: [Option<String>; 3],
}

pub struct Request {
    pub name: Option<String>,
    pub key: String,
    pub value: u8,
    pub reply: oneshot::Sender<Result<()>>,
}
struct Interface {
    state: watch::Receiver<Published>,
    actions: mpsc::Sender<Request>,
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
        let name = (key == "rename").then(|| value.trim().to_owned());
        let value = if name.is_some() {
            0
        } else {
            value
                .parse()
                .map_err(|_| fdo::Error::InvalidArgs("Invalid value".into()))?
        };
        let (reply, rx) = oneshot::channel();
        self.actions
            .try_send(Request {
                name,
                key: key.into(),
                value,
                reply,
            })
            .map_err(|_| fdo::Error::Failed("Service busy".into()))?;
        let result = timeout(Duration::from_secs(12), rx)
            .await
            .map_err(|_| fdo::Error::TimedOut("No response".into()))?;
        result
            .map_err(|_| fdo::Error::Failed("Session ended".into()))?
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok("ok".into())
    }
}
pub async fn serve(
    state: watch::Receiver<Published>,
    actions: mpsc::Sender<Request>,
) -> Result<zbus::Connection> {
    let conn = Builder::session()?
        .serve_at("/PlasmaPods", Interface { state, actions })?
        .build()
        .await?;
    conn.request_name_with_flags(NAME, fdo::RequestNameFlags::DoNotQueue.into())
        .await?;
    Ok(conn)
}
