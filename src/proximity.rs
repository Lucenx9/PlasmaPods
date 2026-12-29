//! Optional BLE proximity. Never publish keys, addresses or advertisements through widget IPC.
mod monitor;
mod notice;
mod readings;
mod recovery;
pub use readings::{Snapshots, now_ms};
#[cfg(test)]
mod tests;
mod wallet;
mod wear;
mod wire;

use crate::{bluetooth::Pair, preferences::Preferences};
use bluer::Address;
use std::collections::{BTreeMap, HashSet};
use tokio::sync::{mpsc, watch};
use wallet::Operation;
use wire::Keys;
pub use wire::REQUEST;
use zbus::Connection;

#[derive(Clone)]
struct Target {
    pair: Pair,
    /// The watch channel can skip a brief connection. This count reveals it, unless the
    /// target was removed in between.
    disconnects: u64,
    enrollment: u64,
    connect_generation: Option<u64>,
    lid_popup: bool,
}
impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.enrollment == other.enrollment
            && self.lid_popup == other.lid_popup
            && self.connect_generation == other.connect_generation
            && self.pair.name == other.pair.name
            && self.pair.connected == other.pair.connected
            && self.pair.device.as_ref().map(bluer::Device::adapter_name)
                == other.pair.device.as_ref().map(bluer::Device::adapter_name)
    }
}

#[derive(Default, Clone, PartialEq)]
struct Settings {
    loss: Option<recovery::Loss>,
    language: u8,
    targets: BTreeMap<Address, Target>,
}

impl Settings {
    fn recovery_after(
        &self,
        previous: &Self,
        timeout: Option<Address>,
        prefs: &Preferences,
    ) -> Option<recovery::Loss> {
        let pair = timeout.or_else(|| previous.loss.map(|loss| loss.pair))?;
        let old = &previous.targets.get(&pair)?.pair;
        let new = self.targets.get(&pair)?;
        let generation = new.connect_generation?;
        if old.device.as_ref()?.adapter_name() != new.pair.device.as_ref()?.adapter_name() {
            return None;
        }
        if timeout.is_some() && old.connected {
            return Some(recovery::Loss {
                pair,
                generation,
                at: readings::since_boot(),
                notify: prefs.get(Some(&pair.to_string())).popup,
            });
        }
        previous.loss.filter(|loss| loss.generation == generation)
    }

    fn transition(&mut self, next: Self, history: &mut BTreeMap<Address, notice::History>) {
        let connected =
            |pairs: &Self, addr| pairs.targets.get(addr).is_some_and(|t| t.pair.connected);
        let count = |pairs: &Self, addr| pairs.targets.get(addr).map_or(0, |t| t.disconnects);
        // A BlueZ restart removes a connected pair and resets its count to zero.
        let dropped = self
            .targets
            .keys()
            .filter(|addr| connected(self, addr) && !connected(&next, addr));
        let missed = next
            .targets
            .keys()
            .filter(|addr| ![0, count(self, addr)].contains(&count(&next, addr)));
        for &addr in dropped.chain(missed) {
            history.entry(addr).or_default().disconnected();
        }
        *self = next;
    }
}

#[derive(Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Removal {
    Pending,
    Failed,
    Removed,
}

struct DeleteKeys {
    addr: Address,
    language: u8,
    result: watch::Sender<Removal>,
}

pub struct Service {
    settings: watch::Sender<Settings>,
    sender: watch::Sender<Snapshots>,
    readings: watch::Receiver<Snapshots>,
    generation: u64,
    connect_generation: u64,
    save: mpsc::Sender<(Address, Keys, u64)>,
    delete: mpsc::UnboundedSender<DeleteKeys>,
    removals: BTreeMap<Address, watch::Receiver<Removal>>,
    pub(super) inhibited: HashSet<Address>,
}
impl Service {
    pub fn new(bus: &Connection) -> Self {
        let (settings, mut changed) = watch::channel(Settings::default());
        let (save, mut responses) = mpsc::channel(8);
        let (delete, mut forget) = mpsc::unbounded_channel::<DeleteKeys>();
        let (sender, readings) = watch::channel(Snapshots::new());
        let mut worker = Worker {
            publisher: readings::Publisher {
                current: changed.clone(),
                sender: sender.clone(),
            },
            bus: bus.clone(),
            loaded: BTreeMap::new(),
            waiting: HashSet::new(),
        };
        tokio::spawn(async move {
            let mut active = Settings::default();
            let mut scan = monitor::ScanState::default();
            loop {
                tokio::select! {
                    biased;
                    Some(request) = forget.recv() => {
                        worker.remove_while_scanning(request, &mut active, &mut scan).await;
                    }
                    event=changed.changed()=>{
                        if event.is_err(){break}
                        active.transition(changed.borrow_and_update().clone(), &mut scan.history);
                        worker.refresh(&active).await;
                    }
                    _=worker.monitor(&active, &mut scan, monitor::wake())=>{},
                    _=worker.missing(&active), if !worker.waiting.is_empty()=>{worker.waiting.clear();},
                    Some((addr,keys,enrollment))=responses.recv()=>{
                        if active.targets.get(&addr).is_some_and(|target|target.enrollment==enrollment){
                            worker.enroll(addr,keys,active.language).await;
                        }
                    }
                }
            }
        });
        Self {
            generation: 0,
            connect_generation: 0,
            sender,
            readings,
            settings,
            save,
            delete,
            removals: BTreeMap::new(),
            inhibited: HashSet::new(),
        }
    }

    pub fn configure(&mut self, pairs: &[Pair], prefs: &Preferences) {
        self.configure_after(pairs, prefs, None);
    }

    pub fn configure_after(
        &mut self,
        pairs: &[Pair],
        prefs: &Preferences,
        timeout: Option<Address>,
    ) {
        let busy = pairs.iter().any(|pair| pair.connected);
        let mut next = Settings {
            loss: None,
            language: prefs.language,
            targets: pairs
                .iter()
                .filter_map(|pair| self.target(pair, prefs, busy))
                .collect(),
        };
        self.settings.send_if_modified(|previous| {
            next.loss = next.recovery_after(previous, timeout, prefs);
            if *previous == next {
                return false;
            }
            *previous = next;
            true
        });
    }

    fn target(
        &mut self,
        pair: &Pair,
        prefs: &Preferences,
        busy: bool,
    ) -> Option<(Address, Target)> {
        let addr = pair.device.as_ref()?.address();
        let opts = prefs.get(Some(&addr.to_string()));
        if !opts.proximity {
            // After a restart, offer an explicit retry without opening the wallet.
            if prefs.pending_key_removals.contains(&addr.to_string()) {
                self.removals
                    .entry(addr)
                    .or_insert_with(|| watch::channel(Removal::Failed).1);
            }
            return None;
        }
        self.removals.remove(&addr);
        let current = self.settings.borrow();
        let previous = current.targets.get(&addr);
        let was_connected = previous.is_some_and(|old| old.pair.connected);
        let disconnected = was_connected && !pair.connected;
        let disconnects = previous.map_or(0, |old| old.disconnects) + u64::from(disconnected);
        let enrollment = previous.map_or(self.generation, |old| old.enrollment);
        if pair.connected && !was_connected {
            self.inhibited.remove(&addr);
        }
        let previous_connect = previous.and_then(|t| t.connect_generation);
        drop(current);
        let connect_generation =
            self.auto_connect_generation(addr, opts.auto_connect && !busy, previous_connect);
        Some((
            addr,
            Target {
                pair: pair.clone(),
                disconnects,
                enrollment,
                connect_generation,
                lid_popup: opts.lid_popup,
            },
        ))
    }

    // A watch receiver may see only the final value after a brief interruption.
    // Keep the same generation only while the pair remains eligible.
    fn auto_connect_generation(
        &mut self,
        addr: Address,
        eligible: bool,
        previous: Option<u64>,
    ) -> Option<u64> {
        if !eligible || self.inhibited.contains(&addr) {
            return None;
        }
        Some(previous.unwrap_or_else(|| {
            self.connect_generation = self.connect_generation.wrapping_add(1);
            self.connect_generation
        }))
    }

    pub fn receive(&self, addr: Address, frame: &[u8]) {
        if let Some(target) = self.settings.borrow().targets.get(&addr)
            && let Some(keys) = Keys::from_response(frame)
        {
            let _ = self.save.try_send((addr, keys, target.enrollment));
        }
    }

    pub fn inhibit(&mut self, addr: Address) {
        self.inhibited.insert(addr);
        self.settings.send_if_modified(|current| {
            current.loss.take_if(|loss| loss.pair == addr);
            current
                .targets
                .get_mut(&addr)
                .is_some_and(|target| target.connect_generation.take().is_some())
        });
    }

    pub fn forget(&mut self, addr: Address, language: u8) {
        // An older queued key response must remain invalid even if the user re-enables quickly.
        self.generation = self.generation.wrapping_add(1);
        self.inhibited.remove(&addr);
        self.settings.send_modify(|current| {
            current.loss.take_if(|loss| loss.pair == addr);
            current.targets.remove(&addr);
        });
        let (result, status) = watch::channel(Removal::Pending);
        self.removals.insert(addr, status);
        if let Err(e) = self.delete.send(DeleteKeys {
            addr,
            language,
            result,
        }) {
            e.0.result.send_replace(Removal::Failed);
        }
    }

    pub fn take_removed(&mut self) -> Vec<String> {
        self.removals
            .extract_if(.., |_, status| *status.borrow() == Removal::Removed)
            .map(|(addr, _)| addr.to_string())
            .collect()
    }

    pub fn removal_failed(&self, addr: Address) -> bool {
        self.removals
            .get(&addr)
            .is_some_and(|status| *status.borrow() == Removal::Failed)
    }

    // Only opaque pair IDs may cross the widget boundary.
    pub fn removals(&self, pairs: &[Pair]) -> BTreeMap<String, Removal> {
        pairs
            .iter()
            .filter_map(|pair| {
                let addr = pair.device.as_ref()?.address();
                let status = *self.removals.get(&addr)?.borrow();
                (status != Removal::Removed).then(|| (pair.id.clone(), status))
            })
            .collect()
    }
}

struct Worker {
    publisher: readings::Publisher,
    bus: Connection,
    loaded: BTreeMap<Address, Option<Keys>>,
    waiting: HashSet<Address>,
}
impl Worker {
    async fn remove_while_scanning(
        &mut self,
        request: DeleteKeys,
        active: &mut Settings,
        scan: &mut monitor::ScanState,
    ) {
        let addr = request.addr;
        // The pair may already be enrolled again. Its new target starts from a clean state.
        active.targets.remove(&addr);
        scan.history.remove(&addr);
        // Observe target changes without consuming the main loop's wallet refresh.
        let mut updates = self.publisher.current.clone();
        active.transition(updates.borrow_and_update().clone(), &mut scan.history);
        self.loaded.remove(&addr);
        self.waiting.remove(&addr);
        // Keep wallet operations ordered while other enrolled pairs continue reporting.
        let removal = self.remove(request);
        tokio::pin!(removal);
        loop {
            tokio::select! {
                _ = &mut removal => break,
                Ok(()) = updates.changed() => {
                    active.transition(updates.borrow_and_update().clone(), &mut scan.history);
                }
                _ = self.monitor(active, scan, monitor::wake()) => {}
            }
        }
    }

    async fn remove(&self, request: DeleteKeys) {
        let DeleteKeys {
            addr,
            language,
            result,
        } = request;
        let removed = wallet::access(&self.bus, addr, Operation::Delete)
            .await
            .is_ok();
        result.send_replace(if removed {
            Removal::Removed
        } else {
            Removal::Failed
        });
        self.publisher.sender.send_modify(|_| {});
        if removed {
            notice::status(
                &self.bus,
                language,
                "Proximity keys removed from KWallet.",
                "Chiavi di prossimità rimosse da KWallet.",
            )
            .await;
        } else {
            notice::status(
                &self.bus,
                language,
                "KWallet could not confirm key removal. Retry in PlasmaPods.",
                "KWallet non ha confermato la rimozione delle chiavi. Riprova in PlasmaPods.",
            )
            .await;
        }
    }

    async fn refresh(&mut self, settings: &Settings) {
        self.waiting
            .retain(|addr| settings.targets.contains_key(addr));
        self.loaded
            .retain(|addr, _| settings.targets.contains_key(addr));
        for &addr in settings.targets.keys() {
            if self.loaded.contains_key(&addr) {
                continue;
            }
            let keys = wallet::access(&self.bus, addr, Operation::Load).await;
            match keys {
                Err(_) => self.wallet_error(settings.language).await,
                Ok(None) => {
                    self.waiting.insert(addr);
                }
                Ok(Some(_)) => {}
            }
            self.loaded.insert(addr, keys.ok().flatten());
        }
    }

    async fn missing(&self, settings: &Settings) {
        // Allow a connected pair to deliver its first response before reporting missing keys.
        if self
            .waiting
            .iter()
            .all(|addr| settings.targets[addr].pair.connected)
        {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
        notice::status(
            &self.bus,
            settings.language,
            "No proximity keys. Reconnect your AirPods to request them.",
            "Chiavi di prossimità mancanti. Riconnetti le AirPods per richiederle.",
        )
        .await;
    }

    async fn enroll(&mut self, addr: Address, keys: Keys, language: u8) {
        self.waiting.remove(&addr);
        if self.loaded.get(&addr).and_then(Option::as_ref) == Some(&keys) {
            return;
        }
        if wallet::access(&self.bus, addr, Operation::Save(&keys))
            .await
            .is_err()
        {
            self.loaded.insert(addr, None);
            self.wallet_error(language).await;
            return;
        }
        self.loaded.insert(addr, Some(keys));
        notice::status(
            &self.bus,
            language,
            "Proximity keys saved in KWallet.",
            "Chiavi di prossimità salvate in KWallet.",
        )
        .await;
    }

    async fn wallet_error(&self, language: u8) {
        notice::status(
            &self.bus,
            language,
            "Proximity unavailable. Unlock KWallet and reconnect.",
            "Prossimità non disponibile. Sblocca KWallet e riconnetti le AirPods.",
        )
        .await;
    }
}
