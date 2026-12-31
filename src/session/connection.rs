mod link_retry;
pub(super) use link_retry::LinkRetry;

use super::{App, Catalog, Link, Pair, Request, Startup, bluetooth};
use crate::{preferences::Controls, profiles::Trigger};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tokio::time::{Duration, timeout};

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
    /// Latest known permissions on this connection. Some AirPods never report them.
    pub(super) permissions: BTreeMap<&'static str, u8>,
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
    pub(super) fn note_permissions(&mut self, device: &plasmapods::Device) {
        for key in ["allowOff", "one"] {
            if let Some(value) = device.permission(key) {
                self.permissions.insert(key, value);
            }
        }
    }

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
    pub(super) async fn retry_bluez_read<T>(
        &mut self,
        error: anyhow::Error,
        retry: &mut LinkRetry,
        next_read: impl Future<Output = T>,
    ) -> Result<T> {
        let restore = std::mem::take(&mut self.restore);
        let current = self.state.current.take();
        let playback = std::mem::take(&mut self.playback);
        retry.attempt(self.retry_bluez(error)).await?;
        // Preferences can publish during the next scan. Keep the previous pair
        // out of the empty radio snapshot until the scan finishes.
        let result = self.while_bluez_busy(next_read).await;
        (self.restore, self.state.current, self.playback) = (restore, current, playback);
        result
    }

    async fn sync_restore(&mut self, retry: &mut LinkRetry) -> Result<()> {
        retry.ensure_connected().await?;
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
        retry.reset_discovery();
        // The subscription still belongs to the previous selection.
        self.rearm_restore(retry);
        if self.restore.changed_adapter(pairs.as_deref()) {
            self.release_adapter(retry);
        }
        let device = self.use_pairs(pairs);
        let dropped = retry.address().filter(|_| device.is_none());
        let auto_connect =
            dropped.is_some_and(|addr| self.prefs.get(Some(&addr.to_string())).auto_connect);
        if auto_connect && retry.confirm_timeout().await {
            self.nearby
                .configure_after(&self.state.pairs, &self.prefs, dropped);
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
        if retry.take_reconnect() {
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
        self.publish()?;
        loop {
            let deadline = retry.deadline();
            tokio::select! {
                _ = &mut catalog_changed => return Ok(()),
                _ = retry.device_ready() => {},
                _ = super::wait_until(deadline) => retry.clear_backoff(),
                _ = self.nearby.changed() => {
                    self.publish()?;
                    continue;
                }
                req = super::next_request(&mut self.rx, &mut self.queued) => {
                    let req = req.context("Bus closed")?;
                    let global = req.global_preference();
                    if self.idle(req).await? {
                        retry.clear_backoff();
                    } else if global {
                        // idle already published the edit. Keep the existing catalog subscription.
                        continue;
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
        let opening = timeout(Duration::from_secs(22), opening);
        tokio::pin!(opening, disconnected);
        loop {
            tokio::select! {
                _ = &mut disconnected => return Ok(None),
                result = &mut opening => {
                    match result? {
                        Ok(link) => return Ok(Some(link)),
                        Err(error) => {
                            self.finish_failed_open(error, disconnected).await?;
                            return Ok(None);
                        }
                    }
                }
                Some(req) = super::next_request(&mut self.rx, &mut self.queued) => {
                    if self.opening_request(req).await? {
                        return Ok(None);
                    }
                }
            }
        }
    }

    async fn finish_failed_open(
        &mut self,
        error: anyhow::Error,
        disconnected: impl Future<Output = ()>,
    ) -> Result<()> {
        let grace = bluetooth::finish_after_read_error(error, disconnected);
        tokio::pin!(grace);
        while self.queued.is_none() {
            let mut req = tokio::select! {
                biased;
                result = &mut grace => return result,
                Some(req) = self.rx.recv() => req,
            };
            // Only the retry loop can clear the delay for this failure.
            if req.key == "refresh" && !req.reply.is_closed() {
                self.queued = Some(req);
                break;
            }
            req.queue_slot.take();
            if self.opening_request(req).await? {
                return Ok(());
            }
        }
        grace.await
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
use zbus::Connection;

#[cfg(test)]
pub(crate) use tests::isolated_bluez;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "../../tests/common/restore_sequences.rs"]
mod restore_sequences;

#[cfg(test)]
#[path = "../../tests/common/session_loop.rs"]
mod session_loop;
