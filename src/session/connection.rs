use super::{App, Catalog, Link, Pair, Request, Startup, bluetooth};
use crate::{preferences::Controls, profiles::Trigger};
use anyhow::{Context, Result};
use futures_util::{FutureExt, StreamExt};
use std::{
    collections::{BTreeSet, HashMap},
    future::pending,
};
use tokio::time::{Duration, Instant, timeout};
use zbus::{
    Connection, Proxy, Variant,
    export::ordered_stream::{self, OrderedStreamExt},
};

type DeviceSignals = (
    Proxy<'static>,
    futures_util::stream::BoxStream<'static, zbus::Message>,
);

const DEVICE: &str = "org.bluez.Device1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

// Keep one deadline across catalog refreshes. Switching pairs or leaving
// BlueZ's connected state discards both the timer and the failure count.
#[derive(Default)]
pub(super) struct LinkRetry {
    address: Option<bluer::Address>,
    failures: usize,
    deadline: Option<Instant>,
    events: Option<DeviceSignals>,
    discovered: bool,
    reconnected: bool,
    timed_out: bool,
}

impl LinkRetry {
    // BlueZ flushes pending signals before replying to Properties.Get. The catalog
    // uses a separate connection, so fence the subscription before discarding it.
    async fn read_connected(&mut self) -> Result<bool> {
        let properties = self
            .events
            .as_ref()
            .context("No Device1 subscription")?
            .0
            .clone();
        self.attempt(async {
            let reply = properties
                .call_method("Get", &(DEVICE, "Connected"))
                .await?;
            let Variant::Bool(connected) = reply.body().deserialize::<Variant>()? else {
                anyhow::bail!("Invalid Connected property");
            };
            Ok(connected)
        })
        .await
    }

    async fn confirm_timeout(&mut self) -> bool {
        let connected = timeout(Duration::from_millis(500), self.read_connected()).await;
        while self.device_ready().now_or_never().is_some() {}
        matches!(connected, Ok(Ok(false))) && self.timed_out
    }

    fn observe(&mut self, address: Option<bluer::Address>) {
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

    // Keep draining Device1 signals during BlueZ retries, socket opening and live sessions.
    async fn attempt<T>(&mut self, session: impl Future<Output = Result<T>>) -> Result<T> {
        tokio::pin!(session);
        loop {
            tokio::select! {
                result = &mut session => return result,
                _ = self.device_ready() => {},
            }
        }
    }

    async fn device_ready(&mut self) {
        if let Some((_, events)) = self.events.as_mut() {
            while let Some(message) = events.next().await {
                let body = message.body();
                if message
                    .header()
                    .member()
                    .is_some_and(|m| m == "Disconnected")
                {
                    self.timed_out = matches!(
                        body.deserialize::<(&str, &str)>(),
                        Ok(("org.bluez.Reason.Timeout", _))
                    );
                    continue;
                }
                let Ok((_, changed, _)) =
                    body.deserialize::<(&str, HashMap<&str, Variant>, Vec<&str>)>()
                else {
                    continue;
                };
                if matches!(changed.get("Connected"), Some(Variant::Bool(true))) {
                    self.deadline = None;
                    self.failures = 0;
                    self.reconnected = true;
                    self.timed_out = false;
                    return;
                }
                if matches!(changed.get("ServicesResolved"), Some(Variant::Bool(true))) {
                    self.deadline = None;
                    self.discovered = true;
                    return;
                }
            }
            self.events = None;
        }
        pending().await
    }
}

// Bluetooth sessions outlive AACP sockets. Only a new connection can apply a
// preset, replay saved controls over changes made since the last replay, drop
// a manual choice that overrides an app rule or repeat a notice (ADR-0003).
#[derive(Default)]
pub(super) struct Restore {
    adapter: Option<String>,
    pub(super) refreshing: Option<String>,
    pub(super) pairs: HashMap<String, PairRestore>,
}

/// One pair's progress since its Bluetooth connection began.
#[derive(Default)]
pub(super) struct PairRestore {
    /// The saved mode was sent or already matched, or an explicit choice replaced it.
    pub(super) mode_done: bool,
    /// The saved mode failed to send. The warning lasts until `mode_done`.
    pub(super) mode_unsent: bool,
    /// An explicit mode to save once a Reading confirms it. A new control channel
    /// can bring that Reading.
    pub(super) save_pending_mode: Option<u8>,
    /// The saved microphone side was sent, already matched or was replaced.
    pub(super) microphone_done: bool,
    /// The other controls had their turn. Later AACP sessions send only `waiting`.
    pub(super) replayed: bool,
    /// Saved controls the AirPods could not take yet or that failed to send.
    pub(super) waiting: Controls,
    /// The waiting controls that failed to send. Only these have a warning.
    pub(super) failed: BTreeSet<String>,
    /// The last request for proximity keys failed to send.
    pub(super) keys_failed: bool,
    /// `BlueZ` was already asked for missing profiles, or the user asked to disconnect.
    pub(super) audio_done: bool,
    /// Consent for stem presses is local. No Reading returns it after an AACP retry.
    pub(super) stem: bool,
    pub(super) noticed: bool,
    pub(super) unannounced: bool,
    /// Dropping the Bluetooth connection also cancels its pending desktop notification.
    pub(super) connection_notice: tokio::task::JoinSet<()>,
    /// The app rule and the manual choice that overrides it. It is not a restore.
    pub(super) trigger: Trigger,
    /// The low battery notices already shown.
    pub(super) alerts: plasmapods::Alerts,
}

impl PairRestore {
    pub(super) fn mode_failed(&self) -> bool {
        self.mode_unsent && !self.mode_done
    }

    /// The side has its turn just before the other controls. Only a failed one is still due.
    pub(super) fn microphone_failed(&self) -> bool {
        self.replayed && !self.microphone_done
    }

    pub(super) fn controls_failed(&self) -> bool {
        self.failed.iter().any(|key| self.waiting.contains_key(key))
    }
}

impl Restore {
    // All pairs in a scan come from the same default adapter. Their IDs follow
    // the headphones, but Device1 paths and Bluetooth connections do not.
    fn changed_adapter(&self, pairs: Option<&[Pair]>) -> bool {
        let first = pairs.unwrap_or_default().first();
        let device = first.and_then(|pair| pair.device.as_ref());
        matches!((self.adapter.as_deref(), device), (Some(old), Some(d)) if old != d.adapter_name())
    }

    pub(super) fn observe(&mut self, pairs: &[Pair]) {
        let connected = |id: &String| pairs.iter().any(|pair| pair.connected && pair.id == *id);
        self.refreshing.take_if(|id| !connected(id));
        self.pairs.retain(|id, _| connected(id));
    }

    pub(super) fn pair(&mut self, id: Option<&str>) -> &mut PairRestore {
        self.pairs
            .entry(id.unwrap_or_default().to_owned())
            .or_default()
    }

    pub(super) fn rearm(&mut self, id: &str) {
        self.pairs.remove(id);
    }
}

// bluer merges MediaControl1.Connected with Device1.Connected and ends its
// stream when any interface disappears. Follow Device1 on this path only.
async fn device_signals(bus: &Connection, path: String) -> zbus::Result<DeviceSignals> {
    let properties = Proxy::new(bus, "org.bluez", path, PROPERTIES).await?;
    let events = properties
        .receive_signal_with_args("PropertiesChanged", &[(0, DEVICE)])
        .await?;
    // A queued reconnect invalidates a timeout. Preserve the order on this connection.
    let device = Proxy::new(bus, "org.bluez", properties.path().to_owned(), DEVICE).await?;
    let reasons = device.receive_signal("Disconnected").await.ok();
    Ok((
        properties,
        ordered_stream::join(events, reasons).into_stream().boxed(),
    ))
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

    // A failed BlueZ read does not end the Bluetooth link. Show the radio state,
    // but keep the pair, its preset, app profile and automatic resume for the next read to judge.
    pub(super) async fn retry_bluez_read(
        &mut self,
        error: anyhow::Error,
        retry: &mut LinkRetry,
    ) -> Result<()> {
        let restore = std::mem::take(&mut self.restore);
        let current = self.state.current.take();
        let playback = std::mem::take(&mut self.playback);
        retry.attempt(self.retry_bluez(error)).await?;
        (self.restore, self.state.current, self.playback) = (restore, current, playback);
        Ok(())
    }

    async fn sync_restore(&mut self, retry: &mut LinkRetry) -> Result<()> {
        if retry.events.is_some() {
            anyhow::ensure!(
                timeout(Duration::from_secs(5), retry.read_connected()).await??,
                "AirPods disconnected"
            );
        }
        self.rearm_restore(retry);
        // A queued reconnect ends the warnings of the connection before it.
        self.publish()
    }

    pub(super) async fn select_link(
        &mut self,
        pairs: Option<Vec<Pair>>,
        retry: &mut LinkRetry,
    ) -> Option<bluer::Device> {
        // Forget earlier discovery before draining signals queued during the scan.
        retry.discovered = false;
        // The subscription still belongs to the previous selection.
        self.rearm_restore(retry);
        if self.restore.changed_adapter(pairs.as_deref()) {
            self.release_adapter(retry);
        }
        let device = self.use_pairs(pairs);
        let dropped = retry.address.filter(|_| device.is_none());
        let auto_connect =
            dropped.is_some_and(|addr| self.prefs.get(Some(&addr.to_string())).auto_connect);
        if auto_connect && retry.confirm_timeout().await {
            self.nearby
                .configure_after(&self.state.pairs, &self.prefs, retry.address);
        }
        self.restore.adapter = device.as_ref().map(|d| d.adapter_name().to_owned());
        retry.observe(device.as_ref().map(bluer::Device::address));
        device
    }

    fn release_adapter(&mut self, retry: &mut LinkRetry) {
        *retry = LinkRetry::default();
        self.reset("radio");
    }

    fn rearm_restore(&mut self, retry: &mut LinkRetry) {
        while retry.device_ready().now_or_never().is_some() {}
        if std::mem::take(&mut retry.reconnected) {
            self.reset_connection_state();
        }
    }

    fn reset_connection_state(&mut self) {
        if let Some(id) = self.state.current.as_deref() {
            self.restore.rearm(id);
            self.restore.refreshing = None;
            self.playback = Default::default();
        }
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
                _ = retry.device_ready() => {},
                _ = super::wait_until(deadline) => retry.deadline = None,
                _ = self.nearby.changed() => continue,
                req = self.rx.recv() => {
                    let retry_requested = self.idle(req.context("Bus closed")?).await?;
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
        retry: &mut LinkRetry,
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
        let Some(link) = retry
            .attempt(self.open_link(Link::open(device.clone()), &mut disconnected))
            .await?
        else {
            return Ok(());
        };
        self.sync_restore(retry).await?;
        let result = retry
            .attempt(self.run_link(&link, disconnected, catalog))
            .await;
        self.state.microphone.stop(&link).await;
        // The AirPods can stay connected, for example if the adapter changes.
        self.state.sync_mute_press(&link).await;
        self.finish_link(retry);
        result
    }

    fn finish_link(&mut self, retry: &mut LinkRetry) {
        if self.restore.adapter.is_none() {
            self.release_adapter(retry);
        }
    }

    pub(super) async fn open_link(
        &mut self,
        opening: impl Future<Output = Result<Link>>,
        disconnected: impl Future<Output = ()>,
    ) -> Result<Option<Link>> {
        // Keep serving requests through the disconnect grace without restarting either timer.
        let attempt = async {
            tokio::pin!(disconnected);
            let result = tokio::select! {
                _ = &mut disconnected => return Ok(None),
                result = timeout(Duration::from_secs(22), opening) => result?,
            };
            match result {
                Ok(link) => Ok(Some(link)),
                Err(error) => {
                    bluetooth::finish_after_read_error(error, disconnected).await?;
                    Ok(None)
                }
            }
        };
        tokio::pin!(attempt);
        loop {
            tokio::select! {
                biased;
                result = &mut attempt => return result,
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
        self.pair_restore().audio_done = true;
        let result = timeout(Duration::from_secs(7), device.disconnect()).await;
        // BlueZ can still finish a request that timed out here.
        if !matches!(result, Ok(Err(_))) {
            self.nearby.inhibit(device.address());
        }
        result
            .context("Disconnection timed out")?
            .context("Could not disconnect")
    }

    pub(super) fn refresh_pairs(&mut self, update: Result<Option<Vec<Pair>>>) -> bool {
        if let Ok(pairs) = &update {
            if self.restore.changed_adapter(pairs.as_deref()) {
                // Release the old subscription as soon as the microphone stops.
                self.restore.adapter = None;
                return false;
            }
            self.restore.observe(pairs.as_deref().unwrap_or_default());
        }
        let connected = self.state.update_pairs(update);
        if !connected {
            self.reset_connection_state();
        }
        connected
    }

    pub(super) async fn bluez_changed(&mut self) -> Result<()> {
        self.state.shutdown_hd().await;
        self.reset("radio");
        self.publish()
    }

    // The restore state of the current pair.
    pub(super) fn pair_restore(&mut self) -> &mut PairRestore {
        self.restore.pair(self.state.current.as_deref())
    }

    // A socket that closes during initial sync has not consumed the Bluetooth reconnect.
    pub(super) fn consume_restore(&mut self, startup: &mut Startup) {
        self.pair_restore().mode_done = true;
        startup.restore_at = None;
    }
}

#[cfg(test)]
pub(crate) use tests::isolated_bluez;

#[cfg(test)]
mod tests {
    use super::super::lifecycle::{
        app, claim, private_bus, private_bus_address, ready_pair, request, shown_error,
    };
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

    pub(super) const PATH: &str = "/org/bluez/hci0/dev_01_01_01_01_01_01";
    const WAIT: Duration = Duration::from_millis(500);

    pub(super) enum Device {
        Connected,
        PendingReconnect,
        PendingTimeout,
    }

    #[zbus::interface(name = "org.bluez.Device1")]
    impl Device {
        async fn disconnect(&self) {
            pending::<()>().await
        }

        #[zbus(property)]
        async fn connected(&self, #[zbus(connection)] bus: &Connection) -> bool {
            // BlueZ flushes pending property changes before replying to Get.
            if matches!(self, Self::PendingTimeout) {
                let body = ("org.bluez.Reason.Timeout", "test");
                bus.emit_signal(None::<&str>, PATH, DEVICE, "Disconnected", &body)
                    .await
                    .unwrap();
                return false;
            }
            if matches!(self, Self::PendingReconnect) {
                reconnect(bus).await.unwrap();
            }
            true
        }
    }

    #[tokio::test]
    async fn disconnect_works_while_controls_are_unavailable() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        let pair = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
        app.state.current = Some(pair.id.clone());
        app.state.pairs = vec![pair.clone()];
        // A simulated pair has no BlueZ device, so an accepted command stops there.
        for (status, error) in [
            ("sync", "Device unavailable"),
            ("unavailable", "Device unavailable"),
            ("offline", "AirPods disconnected"),
        ] {
            app.reset(status);
            let (mut req, _reply) = request("disconnect", 1);
            req.target = Some(pair.id.clone());
            let result = app.idle_request(&req).await.unwrap_err();
            assert_eq!(result.to_string(), error, "{status}");
        }
    }

    // bluer reads the system bus address from the environment, so isolate these tests.
    pub(crate) async fn isolated_bluez() -> Result<Option<(Connection, bluer::Session)>> {
        if let Ok(address) = std::env::var("PLASMAPODS_TEST_BLUEZ_BUS") {
            assert_eq!(std::env::var("DBUS_SYSTEM_BUS_ADDRESS")?, address);
            let bus = zbus::connection::Builder::address(address.as_str())
                .name("org.bluez")
                .serve_at(PATH, Device::Connected)
                .build()
                .await?;
            return Ok(Some((bus, bluer::Session::new().await?)));
        }
        let (_daemon, address) = private_bus_address().await;
        // These sessions are not simulated, so they save the choices they receive.
        let settings = tempfile::tempdir()?;
        let status = tokio::process::Command::new(std::env::current_exe()?)
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .env("PLASMAPODS_TEST_BLUEZ_BUS", &address)
            .env("DBUS_SYSTEM_BUS_ADDRESS", &address)
            .env("XDG_CONFIG_HOME", settings.path())
            .env("XDG_STATE_HOME", settings.path())
            // Nothing here may reach the desktop's players, audio server or notifications.
            .env("DBUS_SESSION_BUS_ADDRESS", &address)
            .env("PATH", settings.path())
            .current_dir(settings.path())
            .status()
            .await?;
        assert!(status.success());
        Ok(None)
    }

    #[tokio::test]
    async fn disconnect_timeout_has_a_translatable_error() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        let error = app.disconnect(&device).await.unwrap_err();
        assert_eq!(error.to_string(), "Disconnection timed out");
        // BlueZ can still finish the request, so auto-connect must stay held.
        assert!(app.nearby.inhibited.contains(&device.address()));
        assert!(app.pair_restore().audio_done);
        Ok(())
    }

    #[derive(Debug, zbus::DBusError)]
    #[zbus(prefix = "org.bluez.Error")]
    enum BluezError {
        InProgress(String),
        Failed(String),
    }

    // BlueZ refuses Connect while another attempt runs: auto-connect, the user or the
    // Plasma applet. That attempt ends after two refusals.
    struct Busy {
        attempts: u8,
        connects: bool,
        fails: bool,
    }

    #[zbus::interface(name = "org.bluez.Device1")]
    impl Busy {
        async fn connect(&mut self) -> Result<(), BluezError> {
            self.attempts += 1;
            match self.attempts {
                1..=2 => Err(BluezError::InProgress("br-connection-busy".into())),
                _ if self.fails => Err(BluezError::Failed("br-connection-page-timeout".into())),
                _ => Ok(()),
            }
        }

        #[zbus(property)]
        fn connected(&self) -> bool {
            self.connects && self.attempts >= 2
        }

        #[zbus(property)]
        fn paired(&self) -> bool {
            true
        }

        #[zbus(property, name = "UUIDs")]
        fn uuids(&self) -> Vec<&str> {
            vec!["74ec2172-0bad-4d01-8f77-997b2be0722a"]
        }
    }

    #[tokio::test]
    async fn only_an_explicit_connect_waits_for_an_attempt_in_progress() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let mut pair = Pair::simulated(1, plasmapods::Model::lookup("A3048").unwrap());
        for (id, wait, connects, fails, attempts) in [
            (2, true, true, false, 2),
            (3, true, false, false, 3),
            (4, true, false, true, 3),
            // Auto-connect must not undo a connection that the user cancels.
            (5, false, false, false, 1),
        ] {
            let address = bluer::Address([id; 6]);
            let path = PATH.replace("01", &format!("{id:02}"));
            let device = Busy {
                attempts: 0,
                connects,
                fails,
            };
            bus.object_server().at(path.as_str(), device).await?;
            pair.device = Some(session.adapter("hci0")?.device(address)?);
            let result = pair.connect(wait).await;
            if wait && !fails {
                assert!(result?);
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.to_string(), "Bluetooth connection failed");
            }
            let device = bus.object_server().interface::<_, Busy>(path).await?;
            assert_eq!(device.get().await.attempts, attempts);
        }
        Ok(())
    }

    #[tokio::test]
    async fn same_pair_on_another_adapter_uses_the_new_device() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let mut app = app(&bus);
        app.state.demo = false;
        let mut retry = LinkRetry::default();
        let mut pair = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
        for (adapter, fresh) in [("hci0", true), ("hci0", false), ("hci1", true)] {
            if adapter == "hci1" {
                bus.object_server().remove::<Device, _>(PATH).await?;
                bus.object_server()
                    .at(PATH.replace("hci0", "hci1"), Device::Connected)
                    .await?;
            }
            pair.device = Some(session.adapter(adapter)?.device(bluer::Address([1; 6]))?);
            let device = app
                .select_link(Some(vec![pair.clone()]), &mut retry)
                .await
                .unwrap();
            retry.listen(&bus, &device).await;
            assert!(retry.events.is_some());
            app.sync_restore(&mut retry).await?;
            assert_eq!(claim(&mut app.restore, &pair.id), fresh);
        }

        // A live scan must release the old adapter even if the next scan fails.
        assert!(app.refresh_pairs(Ok(Some(vec![pair.clone()]))));
        pair.device = Some(session.adapter("hci0")?.device(bluer::Address([1; 6]))?);
        assert!(!app.refresh_pairs(Ok(Some(vec![pair.clone()]))));
        app.finish_link(&mut retry);
        assert!(retry.events.is_none());
        assert!(claim(&mut app.restore, &pair.id));
        Ok(())
    }

    async fn listen(device: Device) -> Result<(tokio::process::Child, Connection, LinkRetry)> {
        let (daemon, address) = private_bus_address().await;
        let bluez = zbus::connection::Builder::address(address.as_str())
            .name("org.bluez")
            .serve_at(PATH, device)
            .build()
            .await?;
        let subscriber = zbus::connection::Builder::address(address.as_str())
            .build()
            .await?;
        let retry = LinkRetry {
            events: Some(device_signals(&subscriber, PATH.into()).await?),
            ..Default::default()
        };
        Ok((daemon, bluez, retry))
    }

    async fn change(bus: &Connection, interface: &str, key: &str, value: bool) -> Result<()> {
        let properties = HashMap::from([(key, Variant::Bool(value))]);
        let body = (interface, properties, Vec::<&str>::new());
        bus.emit_signal(None::<&str>, PATH, PROPERTIES, "PropertiesChanged", &body)
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn a_timeout_queued_during_the_offline_scan_still_counts() -> Result<()> {
        let (_daemon, _bus, mut retry) = listen(Device::PendingTimeout).await?;
        assert!(retry.confirm_timeout().await);
        Ok(())
    }

    #[tokio::test]
    async fn only_a_timeout_on_the_current_link_allows_recovery() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
        for (reason, reconnect, expected) in [
            ("Timeout", false, true),
            ("Local", false, false),
            ("Remote", false, false),
            ("Unknown", false, false),
            ("Timeout", true, false),
            ("Timeout", false, true),
        ] {
            let body = (format!("org.bluez.Reason.{reason}"), "test");
            bus.emit_signal(None::<&str>, PATH, DEVICE, "Disconnected", &body)
                .await?;
            change(&bus, DEVICE, "Connected", false).await?;
            if reconnect {
                change(&bus, DEVICE, "Connected", true).await?;
            }
            // A later discovery signal fences the preceding messages on this bus.
            change(&bus, DEVICE, "ServicesResolved", true).await?;
            retry.discovered = false;
            while !retry.discovered {
                timeout(WAIT, retry.device_ready()).await?;
            }
            assert_eq!(retry.timed_out, expected, "{reason}, reconnect={reconnect}");
        }
        Ok(())
    }

    #[tokio::test]
    async fn retry_follows_device_across_rescan_and_interface_removal() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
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

    async fn reconnect(bus: &Connection) -> Result<()> {
        change(bus, DEVICE, "Connected", false).await?;
        change(bus, DEVICE, "Connected", true).await
    }

    #[tokio::test]
    async fn catalog_disconnect_ends_the_active_app_override() -> Result<()> {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        app.state.demo = false;
        let first = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
        app.use_pairs(Some(vec![first.clone()]));
        app.pair_restore().trigger.change(Some("music".into()));
        let mut offline = first.clone();
        offline.connected = false;
        assert!(!app.refresh_pairs(Ok(Some(vec![offline]))));
        // Connected again by the time the outer loop refreshes the catalog.
        app.use_pairs(Some(vec![first]));
        assert_eq!(
            app.pair_restore().trigger.change(Some("music".into())),
            Some("music")
        );
        Ok(())
    }

    #[tokio::test]
    async fn switch_preserves_the_app_override_only_without_a_reconnect() -> Result<()> {
        let model = plasmapods::Model::lookup("A3048").unwrap();
        let first = Pair::simulated(0, model);
        let mut second = Pair::simulated(1, model);
        second.connected = true;
        let pairs = || Some(vec![first.clone(), second.clone()]);
        let music = || Some("music".to_owned());

        for reconnected in [false, true] {
            let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
            retry.address = Some(bluer::Address([1; 6]));
            let mut app = app(&bus);
            app.state.demo = false;
            app.state.current = Some(first.id.clone());
            app.pair_restore().trigger.change(music());
            app.pair_restore().trigger.manual();
            claim(&mut app.restore, &first.id);
            claim(&mut app.restore, &second.id);
            app.preferred = Some(second.id.clone());
            if reconnected {
                reconnect(&bus).await?;
                timeout(WAIT, retry.device_ready()).await?;
            }

            // The refreshed catalog still shows both pairs connected.
            app.select_link(pairs(), &mut retry).await;
            assert_eq!(app.state.current.as_ref(), Some(&second.id));
            assert!(!claim(&mut app.restore, &second.id));
            app.preferred = Some(first.id.clone());
            app.select_link(pairs(), &mut retry).await;
            assert_eq!(
                app.pair_restore().trigger.change(music()),
                reconnected.then_some("music")
            );
            assert_eq!(claim(&mut app.restore, &first.id), reconnected);
        }
        Ok(())
    }

    #[tokio::test]
    async fn reconnect_during_bluez_retry_rearms_the_pair() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
        let mut app = app(&bus);
        app.state.current = Some("demo-0".into());
        claim(&mut app.restore, "demo-0");
        claim(&mut app.restore, "demo-1");
        app.pair_restore().trigger.change(Some("music".into()));
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        app.rx = rx;
        let mut state = app.tx.subscribe();
        let during_retry = async {
            state.changed().await?;
            assert!(state.borrow().json.contains(r#""status":"radio""#));
            reconnect(&bus).await?;
            let (refresh, reply) = request("refresh", 1);
            tx.send(refresh).await?;
            reply.await?
        };
        let error = anyhow::anyhow!("synthetic read timeout");
        timeout(WAIT, async {
            tokio::try_join!(app.retry_bluez_read(error, &mut retry), during_retry)
        })
        .await??;
        app.sync_restore(&mut retry).await?;
        assert!(claim(&mut app.restore, "demo-0"));
        assert!(!claim(&mut app.restore, "demo-1"));
        assert_eq!(
            app.pair_restore().trigger.change(Some("music".into())),
            Some("music")
        );
        Ok(())
    }

    #[tokio::test]
    async fn discovery_during_read_retry_ends_backoff() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
        retry.failed(false);
        change(&bus, DEVICE, "ServicesResolved", true).await?;
        timeout(WAIT, retry.device_ready()).await?;
        assert!(!retry.waiting());
        Ok(())
    }

    #[tokio::test]
    async fn restore_waits_for_the_device_to_flush_its_reconnect() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::PendingReconnect).await?;
        let mut app = app(&bus);
        app.state.current = Some("demo-0".into());
        claim(&mut app.restore, "demo-0");
        app.pair_restore().waiting.insert("level".into(), 0);
        app.pair_restore().failed.insert("level".into());
        app.reset("sync");
        app.publish()?;
        let shown = app.tx.subscribe();
        assert!(shown.borrow().json.contains("Could not send command"));
        app.sync_restore(&mut retry).await?;
        assert!(claim(&mut app.restore, "demo-0"));
        // The warning belonged to the connection that ended.
        assert!(!shown.borrow().json.contains("Could not send command"));
        Ok(())
    }

    #[tokio::test]
    async fn queued_reconnect_clears_the_previous_profile_warning() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::PendingReconnect).await?;
        let mut app = app(&bus);
        app.state.current = Some("demo-0".into());
        app.state
            .simulate(plasmapods::Model::lookup("A3048").unwrap());
        app.state.demo = false;
        app.pair_restore().trigger.failed =
            Some(crate::preferences::Preset::capture(&app.state.session)?);
        app.reset("sync");
        assert_eq!(shown_error(&mut app), "Could not apply listening profile");
        app.sync_restore(&mut retry).await?;
        assert!(app.pair_restore().trigger.failed.is_none());
        assert_eq!(shown_error(&mut app), "");
        Ok(())
    }

    #[tokio::test]
    async fn fast_reconnect_rearms_the_pair_preset_once() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
        let mut app = app(&bus);
        app.state.current = Some("demo-0".into());
        app.state.restore = true;
        app.consume_restore(&mut Startup::default());
        // The socket can open before zbus queues the reconnect notification.
        reconnect(&bus).await?;
        app.sync_restore(&mut retry).await?;
        assert!(!app.pair_restore().mode_done);
        app.consume_restore(&mut Startup::default());
        retry.attempt(reconnect(&bus)).await?;
        app.sync_restore(&mut retry).await?;
        assert!(!app.pair_restore().mode_done);
        app.consume_restore(&mut Startup::default());
        // A control-channel failure alone must leave manual changes intact.
        assert!(
            retry
                .attempt::<()>(async { anyhow::bail!("AACP only") })
                .await
                .is_err()
        );
        retry.failed(true);
        app.sync_restore(&mut retry).await?;
        assert!(app.pair_restore().mode_done);
        Ok(())
    }

    #[tokio::test]
    async fn reconnect_during_teardown_outlives_the_ready_session() -> Result<()> {
        let (_daemon, bus, mut retry) = listen(Device::Connected).await?;
        let properties = retry.events.as_ref().unwrap().0.clone();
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
                // This reply follows the signals, so none is still on its way here.
                properties
                    .call_method("Get", &(DEVICE, "Connected"))
                    .await?;
                tokio::time::sleep(Duration::from_millis(40)).await;
                anyhow::bail!("synthetic session failure")
            };
            assert!(retry.attempt::<()>(session).await.is_err());
            retry.failed(ready);
            assert_eq!(retry.waiting(), wait, "ready={ready} reconnect={reconnect}");
        }
        assert_eq!(retry.failures, 0);
        Ok(())
    }

    #[tokio::test]
    async fn audio_left_unread_by_a_slow_request_stays_muted() -> Result<()> {
        let Some((_bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let (link, peer) = Link::local(device)?;
        let microphone = crate::microphone::Microphone::default();
        let mute = &microphone.mute;
        let mut frame = [0; 1024];
        let battery = [4, 0, 4, 0, 4, 0, 0];
        peer.send(&battery)?;
        let read = microphone.input().control(&link, &mut frame).await?;
        assert_eq!(read, Some(battery.len()));

        mute.set(true);
        let wait = Duration::from_millis(20);
        let idle = timeout(wait, microphone.input().control(&link, &mut frame)).await;
        assert!(idle.is_err());
        assert_eq!(mute.arriving(), 1);
        // The words arrive while another request keeps the session busy, so tokio has
        // not seen them yet.
        peer.send(&[4, 0, 4, 0, 0x58, 0, 1, 0])?;
        peer.send(&battery)?;
        mute.set(false);
        let read = microphone.input().control(&link, &mut frame).await?;
        assert_eq!(read, Some(battery.len()), "control frames still arrive");
        assert_eq!(mute.arriving(), 1);
        let idle = timeout(wait, microphone.input().control(&link, &mut frame)).await;
        assert!(idle.is_err());
        assert_eq!(mute.arriving(), 2);
        Ok(())
    }

    #[tokio::test]
    async fn allowing_off_keeps_a_failed_cycle_that_excludes_off() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3063").unwrap());
        app.state.demo = false;
        app.prefs
            .remember_control(pair.preference_key(), "cycle", 6);
        app.apply_preferences();
        let mut startup = Startup::default();
        let (link, peer) = Link::local(device.clone())?;
        drop(peer);
        app.replay_saved(Some(&link), &mut startup).await;
        assert_eq!(shown_error(&mut app), "Could not send command");

        // Sends work again. The user enables Off before the next Reading.
        let (link, peer) = Link::local(device)?;
        let (mut req, reply) = request("remember.allowOff", 1);
        req.target = Some(pair.id);
        app.request(req, Some(&link), &mut startup).await?;
        reply.await??;
        let mut sent = [0; 16];
        let size = peer.recv(&mut sent)?;
        assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x34, 1, 0, 0, 0]);
        assert_eq!(shown_error(&mut app), "Could not send command");

        app.handle_frame(&link, &mut sent[..size], &mut startup)
            .await?;
        let size = peer.recv(&mut sent)?;
        assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x1a, 6, 0, 0, 0]);
        assert_eq!(shown_error(&mut app), "");
        Ok(())
    }

    #[tokio::test]
    async fn a_failed_mode_restore_is_retried_on_the_same_connection() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        let model = plasmapods::Model::lookup("A3048").unwrap();
        let pair = ready_pair(&mut app, model);
        app.state.demo = false;
        app.prefs.remember_control(pair.preference_key(), "mode", 2);
        app.apply_preferences();
        let transparency = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];

        let (link, peer) = Link::local(device.clone())?;
        drop(peer);
        let mut startup = Startup::default();
        app.state.session.report(&transparency).unwrap();
        app.schedule_restore(&mut startup);
        app.restore_listening(&mut startup, Some(&link)).await;
        assert_eq!(app.state.session.pending_mode(), None);
        assert_eq!(
            shown_error(&mut app),
            "Could not restore listening settings"
        );
        // The next report on this link schedules another try.
        app.schedule_restore(&mut startup);
        assert!(startup.restore_at.is_some());

        // The control channel fails too, but Bluetooth stays connected.
        app.reset("ready");
        app.state.session.device.model = Some(model);
        let (link, peer) = Link::local(device)?;
        let mut startup = Startup::default();
        app.state.session.report(&transparency).unwrap();
        app.schedule_restore(&mut startup);
        assert!(startup.restore_at.is_some());
        app.restore_listening(&mut startup, Some(&link)).await;
        let mut sent = [0; 16];
        let size = peer.recv(&mut sent)?;
        assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x0d, 2, 0, 0, 0]);
        // A delivered restore is not repeated.
        app.schedule_restore(&mut startup);
        assert!(startup.restore_at.is_none());
        assert!(app.pair_restore().mode_done);
        Ok(())
    }

    // One AACP session on the same Bluetooth connection, up to its settling interval.
    async fn restore_over(app: &mut App<'_>, link: &Link) {
        app.reset("ready");
        app.state.session.device.model = plasmapods::Model::lookup("A3048");
        let transparency = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];
        app.state.session.report(&transparency).unwrap();
        let mut startup = Startup::default();
        app.replay_saved(Some(link), &mut startup).await;
        app.restore_listening(&mut startup, Some(link)).await;
    }

    #[tokio::test]
    async fn a_live_battery_report_spends_its_notice() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
        app.preference("alerts", 1)?;
        app.state.demo = false;
        let (link, _peer) = Link::local(device)?;
        let mut low = [4, 0, 4, 0, 4, 0, 1, 2, 1, 20, 2, 0];
        app.handle_frame(&link, &mut low, &mut Startup::default())
            .await?;
        assert_eq!(app.low_charge(&low), None);
        app.pair_restore().alerts = Default::default();
        assert_eq!(app.low_charge(&low), Some(20));
        Ok(())
    }

    #[tokio::test]
    async fn an_aacp_retry_keeps_the_warning_of_a_failed_restore() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        for (key, warning) in [
            ("level", "Could not send command"),
            ("microphone", "Could not send command"),
            ("mode", "Could not restore listening settings"),
        ] {
            let mut app = app(&bus);
            let model = plasmapods::Model::lookup("A3048").unwrap();
            let pair = ready_pair(&mut app, model).preference_key();
            app.state.demo = false;
            if key == "microphone" {
                app.prefs.set_microphone_side(pair, 2);
            } else {
                app.prefs.remember_control(pair, key, 2);
            }
            let (link, peer) = Link::local(device.clone())?;
            peer.shutdown(std::net::Shutdown::Both)?;
            restore_over(&mut app, &link).await;
            assert_eq!(shown_error(&mut app), warning, "{key}");
            // Only the control channel closes. Bluetooth stays connected.
            for status in ["unavailable", "sync"] {
                app.reset(status);
                assert_eq!(shown_error(&mut app), warning, "{key} {status}");
            }
            let (link, _peer) = Link::local(device.clone())?;
            restore_over(&mut app, &link).await;
            assert_eq!(shown_error(&mut app), "", "{key}");
        }
        Ok(())
    }

    #[tokio::test]
    async fn retrying_the_microphone_side_preserves_an_applied_profile() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        let model = plasmapods::Model::lookup("A3048").unwrap();
        let pair = ready_pair(&mut app, model);
        app.state.demo = false;
        app.prefs.set_microphone_side(pair.preference_key(), 1);
        app.prefs
            .remember_control(pair.preference_key(), "level", 0);
        app.apply_preferences();
        let frame = |key, value| [4, 0, 4, 0, 9, 0, key, value, 0, 0, 0];
        let session = &mut app.state.session;
        session.report(&frame(0x0d, 4)).unwrap();
        session.report(&frame(0x2e, 80)).unwrap();
        app.state.profiles.save(1, session)?;
        session.report(&frame(0x2e, 0)).unwrap();

        // The saved level already matches. Only the microphone side times out.
        let (link, peer) = Link::local(device.clone())?;
        while let Ok(sent) = timeout(Duration::from_millis(20), link.send(&[0])).await {
            sent?;
        }
        let mut startup = Startup::default();
        app.replay_saved(Some(&link), &mut startup).await;
        assert_eq!(shown_error(&mut app), "Could not send command");
        let mut sent = [0; 16];
        while peer.recv(&mut sent).is_ok() {}

        let (mut apply, reply) = request("profileApply", 1);
        apply.target = Some(pair.id);
        app.request(apply, Some(&link), &mut startup).await?;
        reply.await??;
        let size = peer.recv(&mut sent)?;
        assert_eq!(sent[..size], frame(0x2e, 80));
        app.handle_frame(&link, &mut sent[..size], &mut startup)
            .await?;

        assert!(app.pair_restore().waiting.is_empty());
        assert_eq!(app.state.saved_controls["level"], 0);
        // A new control channel on the same Bluetooth connection should retry only the side.
        app.reset("ready");
        app.state.session.device.model = Some(model);
        let (link, peer) = Link::local(device)?;
        app.replay_saved(Some(&link), &mut Startup::default()).await;
        let size = peer.recv(&mut sent)?;
        assert_eq!(sent[..size], frame(0x01, 1));
        assert!(
            peer.recv(&mut sent).is_err(),
            "unexpected second write: {sent:?}"
        );
        assert_eq!(shown_error(&mut app), "");
        Ok(())
    }

    #[tokio::test]
    async fn waiting_controls_survive_frames_received_before_the_model() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
        app.state.demo = false;
        app.prefs
            .remember_control(pair.preference_key(), "press", 1);
        app.apply_preferences();
        let (link, peer) = Link::local(device.clone())?;
        drop(peer);
        app.replay_saved(Some(&link), &mut Startup::default()).await;
        assert_eq!(shown_error(&mut app), "Could not send command");

        // The next AACP session reports a Reading before it identifies the model.
        app.reset("ready");
        let (link, peer) = Link::local(device)?;
        let mut startup = Startup::default();
        let mut mode = [4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0];
        app.handle_frame(&link, &mut mode, &mut startup).await?;
        let mut sent = [0; 16];
        assert!(peer.recv(&mut sent).is_err());
        let mut info = [
            &[4, 0, 4, 0, 0x1d, 0, 2, 0xd5, 0, 4, 0],
            &b"Demo\0A3048\0Test\0"[..],
        ]
        .concat();
        app.handle_frame(&link, &mut info, &mut startup).await?;
        let size = peer.recv(&mut sent)?;
        assert_eq!(sent[..size], [4, 0, 4, 0, 9, 0, 0x17, 1, 0, 0, 0]);
        assert!(app.pair_restore().waiting.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_partly_applied_profile_clears_the_warning_it_resolved() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
        app.state.demo = false;
        let report = |key, value| [4, 0, 4, 0, 9, 0, key, value, 0, 0, 0];
        app.prefs
            .remember_control(pair.preference_key(), "level", 0);
        app.apply_preferences();
        let session = &mut app.state.session;
        session.report(&report(0x0d, 2)).unwrap();
        session.report(&report(0x2e, 80)).unwrap();
        app.state.profiles.save(1, session)?;
        session.report(&report(0x0d, 3)).unwrap();
        session.report(&report(0x2e, 50)).unwrap();
        app.pair_restore().replayed = true;
        app.pair_restore().waiting = [("level".into(), 0)].into();
        app.pair_restore().failed.insert("level".into());
        assert_eq!(shown_error(&mut app), "Could not send command");

        // Leave room in the socket for one frame, so the second write times out.
        let (full, _peer) = Link::local(device.clone())?;
        let mut room = 0;
        while timeout(Duration::from_millis(20), full.send(&[0]))
            .await
            .is_ok()
        {
            room += 1;
        }
        let (link, _peer) = Link::local(device)?;
        for _ in 1..room {
            link.send(&[0]).await?;
        }
        let (mut apply, mut reply) = request("profileApply", 1);
        apply.target = Some(pair.id);
        app.request(apply, Some(&link), &mut Startup::default())
            .await?;
        assert_eq!(
            reply.try_recv()?.unwrap_err().to_string(),
            "Could not send command"
        );
        assert!(app.pair_restore().waiting.is_empty());
        assert_eq!(shown_error(&mut app), "");
        Ok(())
    }

    #[tokio::test]
    async fn a_new_request_for_proximity_keys_clears_the_failed_one() -> Result<()> {
        let Some((bus, session)) = isolated_bluez().await? else {
            return Ok(());
        };
        let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, plasmapods::Model::lookup("A3048").unwrap());
        app.prefs
            .update(Some(pair.preference_key()), "proximity", 1)?;
        app.apply_preferences();
        app.pair_restore().keys_failed = true;
        // The keys are still missing after the control channel closes.
        for status in ["unavailable", "ready"] {
            app.reset(status);
            assert_eq!(shown_error(&mut app), "Could not request proximity keys");
        }
        app.state.session.device.model = Some(plasmapods::Model::lookup("A3048").unwrap());
        let (link, _peer) = Link::local(device)?;
        let (mut enable, mut reply) = request("proximity", 1);
        enable.target = Some(pair.id);
        app.request(enable, Some(&link), &mut Startup::default())
            .await?;
        reply.try_recv()??;
        assert_eq!(shown_error(&mut app), "");
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/common/restore_sequences.rs"]
mod restore_sequences;

#[cfg(test)]
#[path = "../../tests/common/session_loop.rs"]
mod session_loop;
