use anyhow::{Result, bail};
use futures_util::StreamExt;
use zbus::{Connection, Proxy};

use super::{
    Keys, Settings, Target, Worker,
    notice::{self, History, Popup},
};
use anyhow::{Context, ensure};
use bluer::{
    Adapter, Address, AddressType, Device, DeviceEvent, DeviceProperty,
    monitor::{Monitor, MonitorEvent, Pattern},
};
use futures_util::stream::{self, BoxStream};
use std::collections::BTreeMap;
use tokio::time::{Duration, sleep, timeout};
use tokio_stream::StreamMap;

/// `None` means that the same data arrived again. BlueZ reports ManufacturerData only when
/// it changes, so the signal strength is the only sign of an unchanged advertisement.
type Advertisement = Option<(Vec<u8>, bool)>;
type Reports = StreamMap<Address, BoxStream<'static, Advertisement>>;
type Targets<'a> = BTreeMap<Address, (&'a Target, &'a Keys)>;

pub async fn resume(system: &Connection) -> Result<()> {
    let login = Proxy::new(
        system,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let mut signals = login.receive_signal("PrepareForSleep").await?;
    while let Some(signal) = signals.next().await {
        if let Ok(false) = signal.body().deserialize::<bool>() {
            return Ok(());
        }
    }
    bail!("Resume monitor stopped")
}

pub(super) async fn wake() {
    loop {
        if let Ok(system) = Connection::system().await
            && resume(&system).await.is_ok()
        {
            return;
        }
        sleep(Duration::from_secs(30)).await;
    }
}

#[derive(Default)]
pub(super) struct ScanState {
    pub history: BTreeMap<Address, History>,
    warned: bool,
}

impl Worker {
    pub(super) async fn monitor(
        &self,
        settings: &Settings,
        state: &mut ScanState,
        wakeup: impl Future<Output = ()>,
    ) {
        tokio::select! {
            // A cached reading can expire during suspend even when scanning is idle.
            _ = wakeup, if !settings.targets.is_empty() => self.publisher.sender.send_modify(|_| {}),
            _ = self.scan(settings, &mut state.history, &mut state.warned) => {}
        }
    }

    async fn scan(
        &self,
        settings: &Settings,
        history: &mut BTreeMap<Address, History>,
        warned: &mut bool,
    ) {
        let eligible: Targets = settings
            .targets
            .iter()
            .filter(|(_, target)| !target.pair.connected)
            .filter_map(|(&addr, target)| Some((addr, (target, self.loaded.get(&addr)?.as_ref()?))))
            .collect();
        if eligible.is_empty() {
            return std::future::pending().await;
        }
        loop {
            let session = Scan {
                bus: &self.bus,
                targets: &eligible,
                publisher: &self.publisher,
                language: settings.language,
            };
            let _ = session.listen(history, warned).await;
            if !*warned {
                *warned = true;
                notice::status(
                    &self.bus,
                    settings.language,
                    "BlueZ proximity monitoring unavailable. Retrying.",
                    "Monitoraggio di prossimità BlueZ non disponibile. Riprovo.",
                )
                .await;
            }
            sleep(Duration::from_secs(30)).await;
        }
    }
}

struct Scan<'a> {
    bus: &'a Connection,
    publisher: &'a super::readings::Publisher,
    targets: &'a Targets<'a>,
    language: u8,
}

impl Scan<'_> {
    async fn listen(
        &self,
        history: &mut BTreeMap<Address, History>,
        warned: &mut bool,
    ) -> Result<()> {
        let session = bluer::Session::new().await?;
        let adapter = session.default_adapter().await?;
        ensure!(adapter.is_powered().await?);
        let manager = adapter.monitor().await?;
        let options = Monitor {
            // The paired record may follow another Apple record. Resolve the
            // private address in found() before subscribing to this advertiser.
            patterns: Some(vec![Pattern::new(0xff, 0, &[0x4c, 0])]),
            ..Monitor::default()
        };
        let mut monitor = timeout(Duration::from_secs(10), manager.register(options)).await??;
        *warned = false;
        let mut reports = Reports::new();
        loop {
            tokio::select! {
                event=monitor.next()=>self.track(&adapter,&mut reports,event.context("Monitor stopped")?).await,
                Some((rpa,advertisement))=reports.next(), if !reports.is_empty()=>{
                    self.advertisement(history,rpa,advertisement).await;
                }
            }
        }
    }

    fn resolve(&self, rpa: Address) -> Option<(Address, &Target, &Keys)> {
        let mut matches = self
            .targets
            .iter()
            .filter(|(_, (_, keys))| keys.resolves(rpa));
        let (&addr, &(target, keys)) = matches.next()?;
        matches.next().is_none().then_some((addr, target, keys))
    }

    async fn track(&self, adapter: &Adapter, reports: &mut Reports, event: MonitorEvent) {
        match event {
            MonitorEvent::DeviceFound(id) if id.adapter == adapter.name() => {
                self.found(adapter, reports, id.device).await;
            }
            MonitorEvent::DeviceLost(id) => {
                reports.remove(&id.device);
            }
            _ => {}
        }
    }

    async fn found(&self, adapter: &Adapter, reports: &mut Reports, addr: Address) {
        if reports.contains_key(&addr) || self.resolve(addr).is_none() {
            return;
        }
        if let Ok(device) = adapter.device(addr)
            && let Ok(stream) = subscribe(device).await
        {
            reports.insert(addr, stream);
        }
    }

    async fn advertisement(
        &self,
        history: &mut BTreeMap<Address, History>,
        rpa: Address,
        advertisement: Advertisement,
    ) {
        let Some((addr, target, keys)) = self.resolve(rpa) else {
            return;
        };
        let Some((data, live)) = advertisement else {
            let history = history.entry(addr).or_default();
            history.heard(tokio::time::Instant::now(), super::readings::since_boot());
            return;
        };
        let Some(reading) = keys.read(rpa, &data) else {
            return;
        };
        if !disconnected(target).await {
            return;
        }
        let observation = super::readings::Observation::new(&reading, live);
        if !self.publisher.report(addr, target, observation) {
            return;
        }
        let popup = Popup {
            bus: self.bus,
            language: self.language,
            name: &target.pair.name,
            connect_generation: target.connect_generation,
        };
        if history
            .entry(addr)
            .or_default()
            .nearby(&popup, rpa, observation)
            .await
        {
            // Connect only through the paired classic device. Pair::connect rechecks AACP.
            // Never wait for another attempt. The user can still cancel that one.
            let _ = target.pair.connect(false).await;
        }
    }
}

async fn disconnected(target: &Target) -> bool {
    let Some(device) = target.pair.device.as_ref() else {
        return false;
    };
    matches!(device.is_paired().await, Ok(true)) && matches!(device.is_connected().await, Ok(false))
}

async fn subscribe(device: Device) -> Result<BoxStream<'static, Advertisement>> {
    ensure!(device.address_type().await? == AddressType::LeRandom);
    let events = device.events().await?;
    let initial = device
        .manufacturer_data()
        .await?
        .and_then(|mut data| data.remove(&76));
    let updates = events.filter_map(|event| async move { update(event) });
    Ok(stream::iter(initial)
        .map(|data| Some((data, false)))
        .chain(updates)
        .boxed())
}

fn update(event: DeviceEvent) -> Option<Advertisement> {
    match event {
        DeviceEvent::PropertyChanged(DeviceProperty::ManufacturerData(mut data)) => {
            data.remove(&76).map(|data| Some((data, true)))
        }
        DeviceEvent::PropertyChanged(DeviceProperty::Rssi(_)) => Some(None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        Snapshots, readings,
        tests::{FREE, auto_connect_popup, desktop, live, private_bus},
        wire,
    };
    use super::*;
    use tokio::{sync::watch, time::Instant};

    #[tokio::test]
    async fn unchanged_advertisements_keep_the_same_sighting() {
        let (_daemon, bus) = private_bus().await;
        let notices = desktop(&bus).await;
        let addr = Address([1; 6]);
        let rpa = Address([0x51, 0x52, 0x53, 0x6b, 0xec, 0x81]);
        let keys = Keys::from_response(&wire::tests::response()).unwrap();
        let target = Target {
            pair: crate::bluetooth::Pair::simulated(1, plasmapods::Model::lookup("A3048").unwrap()),
            disconnects: 0,
            enrollment: 1,
            connect_generation: Some(1),
            lid_popup: false,
        };
        let (_settings, current) = watch::channel(Settings::default());
        let (sender, _readings) = watch::channel(Snapshots::new());
        let scan = Scan {
            bus: &bus,
            publisher: &readings::Publisher { current, sender },
            targets: &Targets::from([(addr, (&target, &keys))]),
            language: 1,
        };
        let eligible = auto_connect_popup(&bus);
        let blocked = Popup {
            connect_generation: None,
            ..auto_connect_popup(&bus)
        };
        let now = Instant::now();
        let second = Duration::from_secs(1);
        for (next_change, arrives) in [(89, false), (92, true)] {
            let mut history = BTreeMap::new();
            let sighting: &mut History = history.entry(addr).or_default();
            let report = live(&FREE, now - 2 * second);
            sighting.nearby(&blocked, rpa, report).await;
            let shown = notices.len();

            let event = DeviceEvent::PropertyChanged(DeviceProperty::Rssi(-60));
            scan.advertisement(&mut history, rpa, update(event).unwrap())
                .await;
            let sighting = history.get_mut(&addr).unwrap();
            if arrives {
                // The signal strength can also change once the pair is back after a real gap.
                sighting.heard(now + 91 * second, readings::since_boot() + 91 * second);
            }
            let report = live(&FREE, now + next_change * second);
            assert_eq!(sighting.nearby(&eligible, rpa, report).await, arrives);
            assert_eq!(notices.len() - shown, usize::from(arrives));
        }
    }
}
