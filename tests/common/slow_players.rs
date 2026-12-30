use anyhow::Result;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::time::Duration;

pub(super) struct StalledIdentity;
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl StalledIdentity {
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "com.example.Music"
    }

    #[zbus(property)]
    async fn identity(&self) -> String {
        std::future::pending().await
    }
}

struct Slow(Arc<AtomicBool>);
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Slow {
    #[zbus(property)]
    async fn desktop_entry(&self) -> &str {
        self.0.store(true, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(600)).await;
        "com.example.Music"
    }
}

pub(super) async fn slow_instance(client: &zbus::Connection) -> Result<Arc<AtomicBool>> {
    let queried = Arc::new(AtomicBool::new(false));
    client
        .object_server()
        .at("/org/mpris/MediaPlayer2", Slow(queried.clone()))
        .await?;
    client
        .request_name("org.mpris.MediaPlayer2.Example.instance2")
        .await?;
    Ok(queried)
}
