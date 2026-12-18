use super::{App, Catalog, Link, Pair, Request, Startup, bluetooth};
use anyhow::{Context, Result};
use tokio::time::{Duration, Instant, timeout};

// Keep one deadline across catalog refreshes. Switching pairs or leaving
// BlueZ's connected state discards both the timer and the failure count.
#[derive(Default)]
pub(super) struct LinkRetry {
    address: Option<bluer::Address>,
    failures: usize,
    pub(super) deadline: Option<Instant>,
}

impl LinkRetry {
    pub(super) fn observe(&mut self, address: Option<bluer::Address>) {
        if self.address != address {
            *self = Self {
                address,
                ..Self::default()
            };
        }
    }

    pub(super) fn failed(&mut self, was_ready: bool) {
        const FAST_RETRIES_MS: [u64; 3] = [1500, 3000, 6000];
        if was_ready {
            self.failures = 0;
        }
        let delay = FAST_RETRIES_MS
            .get(self.failures)
            .copied()
            .unwrap_or(30_000);
        self.failures = self.failures.saturating_add(1);
        self.deadline = Some(Instant::now() + Duration::from_millis(delay));
    }

    // AirPods can initiate a connection without any discovery event.
    // Resolution only shortens an existing wait, never gates the first open.
    pub(super) fn changed(&mut self, changes: &[bluetooth::Change]) {
        if let Some(address) = self.address
            && changes.contains(&bluetooth::Change::ServicesResolved(address))
        {
            self.deadline = None;
        }
    }
}

impl App<'_> {
    pub(super) async fn wait_for_change(
        &mut self,
        catalog: &mut Catalog<'_>,
        retry: &mut LinkRetry,
    ) -> Result<()> {
        loop {
            self.publish()?;
            tokio::select! {
                changes = catalog.changed() => retry.changed(&changes),
                _ = super::wait_until(retry.deadline) => retry.deadline = None,
                _ = self.nearby.changed() => continue,
                req = self.rx.recv() => {
                    if self.idle(req.context("Bus closed")?).await {
                        retry.deadline = None;
                    }
                }
            }
            return Ok(());
        }
    }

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
