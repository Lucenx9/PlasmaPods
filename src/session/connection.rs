use super::{App, Catalog, Link, Pair, Request, Startup, bluetooth};
use anyhow::{Context, Result};
use futures_util::StreamExt;
use std::{collections::HashMap, future::pending};
use tokio::time::{Duration, Instant, timeout};
use zbus::{Connection, Proxy, Variant, proxy::SignalStream};

const DEVICE: &str = "org.bluez.Device1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

// Keep one deadline across catalog refreshes. Switching pairs or leaving
// BlueZ's connected state discards both the timer and the failure count.
#[derive(Default)]
pub(super) struct LinkRetry {
    address: Option<bluer::Address>,
    failures: usize,
    deadline: Option<Instant>,
    events: Option<SignalStream<'static>>,
    discovered: bool,
    reconnected: bool,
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
        // The previous session's final error can arrive after a reconnect.
        if self.reconnected {
            self.deadline = Some(Instant::now());
            return;
        }
        if was_ready {
            self.failures = 0;
            self.discovered = false;
        }
        const FAST_RETRIES_MS: [u64; 3] = [1500, 3000, 6000];
        let delay = FAST_RETRIES_MS
            .get(self.failures)
            .copied()
            .unwrap_or(30_000);
        self.failures = self.failures.saturating_add(1);
        let millis = if self.discovered { 0 } else { delay };
        self.deadline = Some(Instant::now() + Duration::from_millis(millis));
    }

    pub(super) fn waiting(&self) -> bool {
        self.deadline.is_some_and(|at| at > Instant::now())
    }

    pub(super) async fn listen(&mut self, bus: &Connection, device: &bluer::Device) {
        if self.events.is_none() {
            let adapter = device.adapter_name();
            let address = device.address().to_string().replace(':', "_");
            let path = format!("/org/bluez/{adapter}/dev_{address}");
            self.events = device_signals(bus, path).await.ok();
        }
    }

    // Drain the subscription through initial sync. A successful session
    // discards old discovery notifications when it eventually ends.
    pub(super) async fn attempt(
        &mut self,
        session: impl Future<Output = Result<()>>,
    ) -> Result<()> {
        self.discovered = false;
        self.reconnected = false;
        tokio::pin!(session);
        loop {
            tokio::select! {
                result = &mut session => return result,
                _ = self.device_ready() => {},
            }
        }
    }

    async fn device_ready(&mut self) {
        if let Some(events) = self.events.as_mut() {
            while let Some(message) = events.next().await {
                let body = message.body();
                let Ok((_, changed, _)) =
                    body.deserialize::<(&str, HashMap<&str, Variant>, Vec<&str>)>()
                else {
                    continue;
                };
                if matches!(changed.get("Connected"), Some(Variant::Bool(true))) {
                    self.failures = 0;
                    self.reconnected = true;
                    return;
                }
                if matches!(changed.get("ServicesResolved"), Some(Variant::Bool(true))) {
                    self.discovered = true;
                    return;
                }
            }
            self.events = None;
        }
        pending().await
    }
}

// bluer merges MediaControl1.Connected with Device1.Connected and ends its
// stream when any interface disappears. Follow Device1 on this path only.
async fn device_signals(bus: &Connection, path: String) -> zbus::Result<SignalStream<'static>> {
    Proxy::new(bus, "org.bluez", path, PROPERTIES)
        .await?
        .receive_signal_with_args("PropertiesChanged", &[(0, DEVICE)])
        .await
}

impl App<'_> {
    pub(super) fn stop_conversation(&mut self) {
        if let Some(worker) = self.conversation.take() {
            self.volume_restore.insert(worker.address, worker.finish());
        }
    }

    pub(super) fn start_conversation(&mut self, address: bluer::Address) {
        self.conversation = Some(plasmapods::audio::Conversation::after_restore(
            address,
            self.volume_restore.remove(&address),
        ));
    }

    pub(super) async fn wait_for_change(
        &mut self,
        catalog_changed: impl Future<Output = ()>,
        retry: &mut LinkRetry,
    ) -> Result<()> {
        tokio::pin!(catalog_changed);
        loop {
            self.publish()?;
            let deadline = retry.deadline;
            tokio::select! {
                _ = &mut catalog_changed => return Ok(()),
                _ = retry.device_ready() => retry.deadline = None,
                _ = super::wait_until(deadline) => retry.deadline = None,
                _ = self.nearby.changed() => continue,
                req = self.rx.recv() => {
                    let retry_requested = self.idle(req.context("Bus closed")?).await;
                    if retry_requested {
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

#[cfg(test)]
mod tests {
    use super::super::lifecycle::{app, private_bus};
    use super::*;

    #[test]
    fn aacp_backoff_follows_one_bluetooth_connection() {
        let first = bluer::Address([1; 6]);
        let second = bluer::Address([2; 6]);
        let mut retry = LinkRetry::default();
        retry.observe(Some(first));
        assert!(retry.deadline.is_none());
        let check_delay = |retry: &mut LinkRetry, ready, millis| {
            let delay = Duration::from_millis(millis);
            let earliest = Instant::now() + delay;
            retry.failed(ready);
            assert!((earliest..=Instant::now() + delay).contains(&retry.deadline.unwrap()));
        };
        for millis in [1500, 3000, 6000, 30000, 30000] {
            check_delay(&mut retry, false, millis);
            let deadline = retry.deadline;
            retry.observe(Some(first));
            assert_eq!(retry.deadline, deadline);
        }
        check_delay(&mut retry, true, 1500);
        for address in [None, Some(first), Some(second)] {
            retry.observe(address);
            assert!(retry.deadline.is_none());
            if address.is_some() {
                check_delay(&mut retry, false, 1500);
            }
        }
    }

    const PATH: &str = "/org/bluez/hci0/dev_01_01_01_01_01_01";
    const WAIT: Duration = Duration::from_millis(500);

    async fn listen(bus: &Connection) -> Result<LinkRetry> {
        bus.request_name("org.bluez").await?;
        Ok(LinkRetry {
            events: Some(device_signals(bus, PATH.into()).await?),
            ..Default::default()
        })
    }

    async fn change(bus: &Connection, interface: &str, key: &str, value: bool) -> Result<()> {
        let properties = HashMap::from([(key, Variant::Bool(value))]);
        let body = (interface, properties, Vec::<&str>::new());
        bus.emit_signal(None::<&str>, PATH, PROPERTIES, "PropertiesChanged", &body)
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn retry_follows_device_across_rescan_and_interface_removal() -> Result<()> {
        let (_daemon, bus) = private_bus().await;
        let mut retry = listen(&bus).await?;
        let mut app = app(&bus);
        let (_tx, rx) = tokio::sync::mpsc::channel(1);
        app.rx = rx;
        retry.failed(false);
        app.wait_for_change(async {}, &mut retry).await?;
        assert!(retry.waiting());
        for connected in [false, true] {
            change(&bus, "org.bluez.MediaControl1", "Connected", connected).await?;
        }
        change(&bus, DEVICE, "ServicesResolved", false).await?;
        let quiet = timeout(Duration::from_millis(40), retry.device_ready()).await;
        assert!(quiet.is_err());
        let removed = (
            zbus::ObjectPath::try_from(PATH)?,
            vec!["org.bluez.Battery1"],
        );
        bus.emit_signal(
            None::<&str>,
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "InterfacesRemoved",
            &removed,
        )
        .await?;
        for connected in [false, true] {
            change(&bus, DEVICE, "Connected", connected).await?;
        }
        timeout(WAIT, app.wait_for_change(pending(), &mut retry)).await??;
        assert!(!retry.waiting());
        assert_eq!(retry.failures, 0);
        let due = Instant::now() + Duration::from_millis(10);
        retry.deadline = Some(due);
        app.wait_for_change(pending(), &mut retry).await?;
        assert!(Instant::now() >= due);
        assert!(retry.deadline.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn reconnect_during_teardown_outlives_the_ready_session() -> Result<()> {
        let (_daemon, bus) = private_bus().await;
        let mut retry = listen(&bus).await?;
        let cases = [
            (false, false, false),
            (true, false, true),
            (true, true, false),
        ];
        for (ready, reconnect, wait) in cases {
            let session = async {
                if reconnect {
                    change(&bus, DEVICE, "Connected", false).await?;
                    change(&bus, DEVICE, "Connected", true).await?;
                }
                change(&bus, DEVICE, "ServicesResolved", true).await?;
                tokio::time::sleep(Duration::from_millis(40)).await;
                anyhow::bail!("synthetic session failure")
            };
            assert!(retry.attempt(session).await.is_err());
            retry.failed(ready);
            assert_eq!(retry.waiting(), wait, "ready={ready} reconnect={reconnect}");
        }
        assert_eq!(retry.failures, 0);
        Ok(())
    }
}
