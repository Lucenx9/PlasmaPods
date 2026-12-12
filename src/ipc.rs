use anyhow::Result;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Duration, timeout},
};
use zbus::{connection::Builder, fdo};

const NAME: &str = "io.github.Lucenx9.PlasmaPods";
pub struct Request {
    pub key: String,
    pub value: u8,
    pub reply: oneshot::Sender<Result<()>>,
}
struct Interface {
    state: watch::Receiver<String>,
    actions: mpsc::Sender<Request>,
}

#[zbus::interface(name = "io.github.Lucenx9.PlasmaPods")]
impl Interface {
    // Plasma 6.3 has asyncCall but no DBus.Properties. Wait returns immediately
    // on a change and renews before Qt's default 25-second D-Bus deadline.
    async fn wait(&self, previous: &str) -> String {
        let mut state = self.state.clone();
        let same = state.borrow_and_update().as_str() == previous;
        if same {
            let _ = timeout(Duration::from_secs(18), state.changed()).await;
        }
        state.borrow().clone()
    }

    async fn set(&self, key: &str, value: &str) -> fdo::Result<String> {
        let value = value
            .parse()
            .map_err(|_| fdo::Error::InvalidArgs("Valore non valido".into()))?;
        let (reply, rx) = oneshot::channel();
        self.actions
            .try_send(Request {
                key: key.into(),
                value,
                reply,
            })
            .map_err(|_| fdo::Error::Failed("Comando occupato".into()))?;
        let result = timeout(Duration::from_secs(12), rx)
            .await
            .map_err(|_| fdo::Error::TimedOut("Nessuna risposta".into()))?;
        result
            .map_err(|_| fdo::Error::Failed("Sessione terminata".into()))?
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok("ok".into())
    }
}
pub async fn serve(
    state: watch::Receiver<String>,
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
