use anyhow::{Context, Result};
use futures_util::{FutureExt, StreamExt};
use std::{collections::HashMap, future::pending};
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
pub(in crate::session) struct LinkRetry {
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

    pub(super) async fn ensure_connected(&mut self) -> Result<()> {
        if self.events.is_some() {
            anyhow::ensure!(
                timeout(Duration::from_secs(5), self.read_connected()).await??,
                "AirPods disconnected"
            );
        }
        Ok(())
    }

    pub(super) async fn confirm_timeout(&mut self) -> bool {
        let connected = timeout(Duration::from_millis(500), self.read_connected()).await;
        self.drain_signals();
        matches!(connected, Ok(Ok(false))) && self.timed_out
    }

    fn drain_signals(&mut self) {
        while self.device_ready().now_or_never().is_some() {}
    }

    pub(super) fn take_reconnect(&mut self) -> bool {
        self.drain_signals();
        std::mem::take(&mut self.reconnected)
    }

    pub(super) fn reset_discovery(&mut self) {
        self.discovered = false;
    }

    pub(super) fn address(&self) -> Option<bluer::Address> {
        self.address
    }

    pub(super) fn observe(&mut self, address: Option<bluer::Address>) {
        if self.address != address {
            *self = Self {
                address,
                ..Self::default()
            };
        }
    }

    pub(in crate::session) fn failed(&mut self, was_ready: bool) {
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

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub(super) fn clear_backoff(&mut self) {
        self.deadline = None;
    }

    pub(in crate::session) fn waiting(&self) -> bool {
        self.deadline.is_some_and(|at| at > Instant::now())
    }

    pub(in crate::session) async fn listen(&mut self, bus: &Connection, device: &bluer::Device) {
        if self.events.is_none() {
            let adapter = device.adapter_name();
            let address = device.address().to_string().replace(':', "_");
            let path = format!("/org/bluez/{adapter}/dev_{address}");
            self.events = device_signals(bus, path).await.ok();
        }
    }

    // Keep draining Device1 signals during BlueZ retries, socket opening and live sessions.
    pub(super) async fn attempt<T>(
        &mut self,
        session: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        tokio::pin!(session);
        loop {
            tokio::select! {
                result = &mut session => return result,
                _ = self.device_ready() => {},
            }
        }
    }

    pub(super) async fn device_ready(&mut self) {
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
                    self.clear_backoff();
                    self.failures = 0;
                    self.reconnected = true;
                    self.timed_out = false;
                    return;
                }
                if matches!(changed.get("ServicesResolved"), Some(Variant::Bool(true))) {
                    self.clear_backoff();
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

#[cfg(test)]
pub(super) mod tests;
