use super::{App, Catalog, Link, Pair, Request, Startup, bluetooth};
use anyhow::{Context, Result};
use tokio::time::{Duration, timeout};

impl App<'_> {
    pub(super) async fn connected(
        &mut self,
        device: bluer::Device,
        catalog: &mut Catalog<'_>,
    ) -> Result<()> {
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
        let Some(link) = self
            .open_link(Link::open(device.clone()), &mut disconnected)
            .await?
        else {
            return Ok(());
        };
        let result = self.run_link(&link, disconnected, catalog).await;
        self.state.microphone.stop(&link).await;
        result
    }

    pub(super) async fn open_link(
        &mut self,
        opening: impl Future<Output = Result<Link>>,
        disconnected: impl Future<Output = ()>,
    ) -> Result<Option<Link>> {
        let opening = timeout(Duration::from_secs(22), opening);
        tokio::pin!(opening, disconnected);
        loop {
            tokio::select! {
                _ = &mut disconnected => return Ok(None),
                result = &mut opening => {
                    match result? {
                        Ok(link) => return Ok(Some(link)),
                        Err(error) => {
                            bluetooth::finish_after_read_error(error, disconnected).await?;
                            return Ok(None);
                        }
                    }
                }
                Some(req) = self.rx.recv() => {
                    if self.opening_request(req).await? {
                        return Ok(None);
                    }
                }
            }
        }
    }

    async fn opening_request(&mut self, req: Request) -> Result<bool> {
        if req.reply.is_closed() {
            return Ok(false);
        }
        let result = self.idle_request(&req).await;
        let quit = result.is_ok() && matches!(req.key.as_str(), "select" | "disconnect");
        self.finish_request(req, result, quit)
    }

    pub(super) async fn disconnect(&mut self, device: &bluer::Device) -> Result<()> {
        timeout(Duration::from_secs(7), device.disconnect())
            .await?
            .context("Could not disconnect")?;
        self.nearby.inhibit(device.address());
        Ok(())
    }

    pub(super) fn refresh_pairs(&mut self, update: Result<Option<Vec<Pair>>>) -> bool {
        if let Ok(pairs) = &update {
            self.restore.observe(pairs.as_deref().unwrap_or_default());
        }
        self.state.update_pairs(update)
    }

    pub(super) async fn bluez_changed(&mut self) -> Result<()> {
        self.state.microphone.shutdown().await;
        self.reset("radio");
        self.publish()
    }

    pub(super) fn startup(&self) -> Result<Startup> {
        let id = self
            .state
            .current
            .as_deref()
            .context("Device unavailable")?;
        Ok(Startup {
            allow_restore: (self.state.restore || self.state.saved_controls.contains_key("mode"))
                && !self.restore.0.contains(id),
            ..Startup::default()
        })
    }

    // A socket that closes during initial sync has not consumed the Bluetooth reconnect.
    pub(super) fn consume_restore(&mut self, startup: &mut Startup) {
        if let Some(id) = self.state.current.as_deref() {
            self.restore.claim(id);
        }
        startup.allow_restore = false;
        startup.restore_at = None;
    }
}
