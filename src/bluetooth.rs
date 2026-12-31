use anyhow::{Context, Result, bail, ensure};
#[cfg(not(test))]
use bluer::AddressType;
use bluer::{
    Device, Session, Uuid,
    l2cap::{Security, SecurityLevel, SeqPacket, Socket, SocketAddr},
};
use tokio::time::{Duration, sleep, timeout};

const AACP: Uuid = Uuid::from_u128(0x74ec2172_0bad_4d01_8f77_997b2be0722a);
const HELLO: &[u8] = &[0, 0, 4, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// LibrePods associates bits 0x28 with Adaptive Volume, which nothing here handles. With them
/// AirPods Pro 2 could stay at full volume (librepods-org/librepods#27).
const FEATURES: &[u8] = &[4, 0, 4, 0, 0x4d, 0, 0xd7, 0, 0, 0, 0, 0, 0, 0];
const NOTIFY: &[u8] = &[4, 0, 4, 0, 0x0f, 0, 0xff, 0xff, 0xff, 0xff];

use bluer::{AdapterEvent, AdapterProperty, DeviceEvent, DeviceProperty, ErrorKind};
use futures_util::{
    StreamExt,
    stream::{BoxStream, SelectAll},
};

pub type Changes = SelectAll<BoxStream<'static, ()>>;

#[derive(Clone, serde::Serialize)]
pub struct Pair {
    pub id: String,
    pub name: String,
    pub connected: bool,
    #[serde(skip)]
    pub device: Option<Device>,
    #[serde(skip)]
    pub demo: Option<plasmapods::Model>,
}

impl Pair {
    pub fn simulated(index: usize, model: plasmapods::Model) -> Self {
        Self {
            id: format!("demo-{index}"),
            name: model.name.into(),
            connected: index == 0,
            device: None,
            demo: Some(model),
        }
    }
    pub fn preference_key(&self) -> String {
        self.device
            .as_ref()
            .map(|d| d.address().to_string())
            .unwrap_or_else(|| self.id.clone())
    }
    async fn read(device: Device) -> bluer::Result<Self> {
        use std::{
            hash::{BuildHasher, RandomState},
            sync::LazyLock,
        };
        static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
        let id = format!("{:016x}", KEYS.hash_one(device.address()));
        let alias = device.alias().await.unwrap_or_default();
        let name = if alias.is_empty()
            || alias
                .replace('-', ":")
                .eq_ignore_ascii_case(&device.address().to_string())
        {
            "AirPods".into()
        } else {
            alias
        };
        Ok(Self {
            id,
            name,
            connected: device.is_connected().await?,
            device: Some(device),
            demo: None,
        })
    }
    /// Returns whether a new Bluetooth connection opened during this call.
    /// `wait` retries while another program or auto-connect is connecting the pair.
    pub async fn connect(&self, wait: bool) -> Result<bool> {
        let device = self.device.as_ref().context("Device unavailable")?;
        timeout(Duration::from_secs(9), async {
            ensure!(
                eligibility(device).await? == Eligibility::Supported,
                "Device unavailable"
            );
            if device.is_connected().await? {
                return Ok(false);
            }
            while let Err(error) = device.connect().await {
                if !wait || error.kind != ErrorKind::InProgress {
                    return Err(error.into());
                }
                sleep(Duration::from_millis(250)).await;
                if device.is_connected().await? {
                    break;
                }
            }
            Ok(true)
        })
        .await
        .context("Connection timed out")?
        .context("Bluetooth connection failed")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Eligibility {
    Unpaired,
    NoAacp,
    Supported,
}

async fn eligibility(device: &Device) -> bluer::Result<Eligibility> {
    if !device.is_paired().await? {
        return Ok(Eligibility::Unpaired);
    }
    if device.uuids().await?.is_some_and(|ids| ids.contains(&AACP)) {
        Ok(Eligibility::Supported)
    } else {
        Ok(Eligibility::NoAacp)
    }
}

pub struct Catalog<'a> {
    session: &'a Session,
    changes: Changes,
}

impl<'a> Catalog<'a> {
    pub fn new(session: &'a Session) -> Self {
        Self {
            session,
            changes: Changes::new(),
        }
    }
    pub async fn changed(&mut self) {
        self.changes.next().await;
    }
    // Keep an in-flight scan alive across socket reads. A failed scan is retried
    // even if BlueZ sends no further events.
    pub fn updates(&mut self) -> impl futures_util::Stream<Item = Result<Option<Vec<Pair>>>> {
        futures_util::stream::unfold((self, false), |(catalog, retry)| async move {
            if retry {
                sleep(Duration::from_secs(5)).await;
            } else {
                catalog.changed().await;
            }
            let update = catalog.refresh().await;
            let failed = update.is_err();
            Some((update, (catalog, failed)))
        })
    }

    pub async fn refresh(&mut self) -> Result<Option<Vec<Pair>>> {
        let (pairs, changes) = timeout(Duration::from_secs(5), discover(self.session)).await??;
        self.changes = changes;
        Ok(pairs)
    }
}

// Subscribe before each read so a change during enumeration is queued.
async fn discover(session: &Session) -> Result<(Option<Vec<Pair>>, Changes)> {
    let mut changes = Changes::new();
    changes.push(session.events().await?.map(|_| ()).boxed());
    let adapter = match session.default_adapter().await {
        Ok(adapter) => adapter,
        Err(e) if e.kind == ErrorKind::NotFound => return Ok((None, changes)),
        Err(e) => return Err(e.into()),
    };
    changes.push(
        adapter
            .events()
            .await?
            .filter_map(|event| async move {
                match event {
                    AdapterEvent::PropertyChanged(AdapterProperty::Powered(_))
                    | AdapterEvent::DeviceAdded(_)
                    | AdapterEvent::DeviceRemoved(_) => Some(()),
                    _ => None,
                }
            })
            // BlueR ends this stream when any interface leaves the adapter path.
            // Refresh even if Adapter1 remains and the session emits no event.
            .chain(futures_util::stream::once(async {}))
            .boxed(),
    );
    if !adapter.is_powered().await? {
        return Ok((None, changes));
    }
    let mut pairs = Vec::new();
    let mut addresses = adapter.device_addresses().await?;
    addresses.sort();
    // Bound outstanding BlueZ requests and yield pairs in address order even
    // when later devices reply first. Each read owns its subscriptions until then.
    let mut reads = futures_util::stream::iter(addresses)
        .map(|address| {
            let device = adapter.device(address);
            async move {
                let mut events = Changes::new();
                let pair = observe_pair(device?, &mut events).await;
                Ok::<_, bluer::Error>((pair, events))
            }
        })
        .buffered(32);
    while let Some(read) = reads.next().await {
        let (pair, events) = read?;
        changes.extend(events);
        match pair {
            Ok(Some(pair)) => pairs.push(pair),
            Ok(None) => {}
            Err(e) if matches!(e.kind, ErrorKind::NotFound | ErrorKind::DoesNotExist) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok((Some(pairs), changes))
}

async fn observe_pair(device: Device, changes: &mut Changes) -> bluer::Result<Option<Pair>> {
    let events = device.events().await?;
    let eligible = eligibility(&device).await;
    // Discovery skips vanished devices. Keep all triggers if the read failed.
    let status = eligible.as_ref().ok().copied();
    changes.push(
        events
            .filter_map(move |event| device_change(event, status))
            .boxed(),
    );
    if eligible? != Eligibility::Supported {
        return Ok(None);
    }
    Pair::read(device).await.map(Some)
}

async fn device_change(event: DeviceEvent, status: Option<Eligibility>) -> Option<()> {
    let DeviceEvent::PropertyChanged(property) = event;
    match property {
        DeviceProperty::Paired(_) => Some(()),
        DeviceProperty::Uuids(_) => (status != Some(Eligibility::Unpaired)).then_some(()),
        DeviceProperty::Connected(_) | DeviceProperty::Alias(_) => {
            matches!(status, None | Some(Eligibility::Supported)).then_some(())
        }
        _ => None,
    }
}

pub async fn disconnected<S: futures_util::Stream<Item = DeviceEvent>>(
    events: S,
    connected: impl AsyncFn() -> bluer::Result<bool>,
    subscribe: impl AsyncFn() -> bluer::Result<S>,
) {
    futures_util::pin_mut!(events);
    loop {
        match events.next().await {
            Some(DeviceEvent::PropertyChanged(DeviceProperty::Paired(false))) => return,
            // bluer also maps MediaControl1.Connected on this path.
            Some(DeviceEvent::PropertyChanged(DeviceProperty::Connected(false))) => {}
            Some(_) => continue,
            None => {
                // Removing any interface ends the stream. Subscribe before checking Device1.
                let Ok(next) = subscribe().await else { return };
                events.set(next);
            }
        }
        if device_gone(connected().await) {
            return;
        }
    }
}

fn device_gone(status: bluer::Result<bool>) -> bool {
    match status {
        Ok(connected) => !connected,
        Err(e) => matches!(e.kind, ErrorKind::NotFound | ErrorKind::DoesNotExist),
    }
}

pub async fn finish_after_read_error(
    error: anyhow::Error,
    disconnected: impl Future<Output = ()>,
) -> Result<()> {
    // L2CAP can close before BlueZ reports the device disconnect.
    timeout(Duration::from_secs(1), disconnected)
        .await
        .map_err(|_| error)
}

fn control_socket() -> std::io::Result<Socket<SeqPacket>> {
    let socket = Socket::new_seq_packet()?;
    socket.bind(SocketAddr::any_br_edr())?;
    // A 0x58 audio packet can exceed Linux's 672-byte default. Request the
    // receive MTU reported for iOS before the peer chooses its packet size.
    if socket.set_recv_mtu(2582).is_err() {
        eprintln!("AACP: could not increase the receive MTU");
    }
    // Max can withhold the first model and battery reports on a Low channel.
    // Set the minimum before connecting, when the model is still unknown.
    let security = socket.security()?;
    if security.level < SecurityLevel::Medium {
        socket.set_security(Security {
            level: SecurityLevel::Medium,
            ..security
        })?;
    }
    Ok(socket)
}

#[cfg(not(test))]
pub(crate) async fn dictation_channel(pair: bluer::Address) -> Result<SeqPacket> {
    let remote = SocketAddr::new(pair, AddressType::BrEdr, 0x001f);
    let channel = control_socket()?.connect(remote).await?;
    Link::wait_ready(&channel).await?;
    Ok(channel)
}

#[derive(Clone)]
pub struct Link {
    pub device: Device,
    socket: std::sync::Arc<SeqPacket>,
}
impl Link {
    // Frames sent on this link reach the returned socket. Shutting it down makes every
    // send fail at once. If it is dropped, later sends look unready and retry for a second.
    #[cfg(test)]
    pub fn local(device: Device) -> std::io::Result<(Self, std::os::unix::net::UnixDatagram)> {
        use std::os::{fd::IntoRawFd, unix::net::UnixDatagram};
        let (local, peer) = UnixDatagram::pair()?;
        local.set_nonblocking(true)?;
        peer.set_nonblocking(true)?;
        // SAFETY: into_raw_fd hands over the only owner of this open descriptor.
        let socket = unsafe { SeqPacket::from_raw_fd(local.into_raw_fd()) }?;
        let socket = socket.into();
        Ok((Self { device, socket }, peer))
    }

    pub async fn open(device: Device) -> Result<Self> {
        let link = Self::connect(device).await?;
        link.send(HELLO).await?;
        sleep(Duration::from_millis(300)).await;
        link.subscribe().await?;
        Ok(link)
    }

    #[cfg(not(test))]
    async fn connect(device: Device) -> Result<Self> {
        let address = SocketAddr::new(device.address(), AddressType::BrEdr, 0x1001);
        let link = Self {
            device,
            socket: control_socket()?.connect(address).await?.into(),
        };
        timeout(Duration::from_secs(10), Self::wait_ready(&link.socket))
            .await
            .context("L2CAP channel not ready")??;
        Ok(link)
    }

    // Tests never reach the radio. They hold the AirPods' end of each new link.
    #[cfg(test)]
    async fn connect(device: Device) -> Result<Self> {
        let (link, peer) = Self::local(device)?;
        let airpods = tests::AIRPODS.get().context("No simulated AirPods")?;
        airpods.send(peer)?;
        Ok(link)
    }

    #[cfg(not(test))]
    async fn wait_ready(socket: &SeqPacket) -> Result<()> {
        loop {
            match socket.peer_addr() {
                Ok(peer) if peer.cid != 0 => return Ok(()),
                Err(e) if e.kind() != std::io::ErrorKind::NotConnected => return Err(e.into()),
                _ => sleep(Duration::from_millis(100)).await,
            }
        }
    }

    pub async fn subscribe(&self) -> Result<()> {
        self.send(FEATURES).await?;
        sleep(Duration::from_millis(300)).await;
        self.request_reports().await?;
        self.send(&[4, 0, 4, 0, 0x29, 0, 255, 255, 255, 255, 255, 255, 255, 255])
            .await
    }
    pub async fn request_reports(&self) -> Result<()> {
        self.send(NOTIFY).await
    }

    pub async fn send(&self, frame: &[u8]) -> Result<()> {
        for attempt in 0..10 {
            match timeout(Duration::from_secs(2), self.socket.send(frame))
                .await
                .context("Send timed out")?
            {
                Ok(n) => {
                    ensure!(n == frame.len(), "Incomplete send");
                    return Ok(());
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotConnected && attempt < 9 => {
                    sleep(Duration::from_millis(100)).await
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("Channel unavailable")
    }
    pub fn receive_mtu(&self) -> Option<usize> {
        self.socket.recv_mtu().ok().filter(|&mtu| mtu > 0)
    }

    /// Ask the kernel, since tokio learns about new packets late.
    pub fn drained(&self) -> bool {
        let socket: &Socket<SeqPacket> = (*self.socket).as_ref();
        socket.input_buffer().is_ok_and(|bytes| bytes == 0)
    }

    pub async fn receive(&self, buf: &mut [u8]) -> Result<usize> {
        let n = self.socket.recv(buf).await?;
        ensure!(n != 0, "Channel closed");
        Ok(n)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use futures_util::{FutureExt, stream};
    use std::os::unix::net::UnixDatagram;

    pub static AIRPODS: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<UnixDatagram>> =
        std::sync::OnceLock::new();

    #[tokio::test]
    async fn aacp_requests_medium_security_and_room_for_hd_audio() -> std::io::Result<()> {
        use rustix::io::Errno;

        // A local socket needs no adapter or peer. Some CI kernels omit Bluetooth.
        let socket = match control_socket() {
            Err(error)
                if matches!(
                    Errno::from_io_error(&error),
                    Some(Errno::AFNOSUPPORT | Errno::PROTONOSUPPORT)
                ) =>
            {
                eprintln!("Skipping L2CAP socket check on a kernel without Bluetooth");
                return Ok(());
            }
            result => result?,
        };
        assert!(socket.security()?.level >= SecurityLevel::Medium);
        // A 0x58 header followed by four timestamps, lengths and full AAC units.
        let packet_size = 22 + 4 * (4 + 1 + u16::from(u8::MAX));
        let mtu = socket.recv_mtu()?;
        assert!(mtu >= packet_size, "MTU {mtu} below {packet_size} bytes");
        Ok(())
    }

    fn event(property: DeviceProperty) -> impl futures_util::Stream<Item = DeviceEvent> {
        stream::iter([DeviceEvent::PropertyChanged(property)]).chain(stream::pending())
    }

    #[tokio::test]
    async fn unsupported_device_details_do_not_refresh_the_catalog() {
        for (property, unpaired, unsupported, supported) in [
            (DeviceProperty::Connected(true), false, false, true),
            (DeviceProperty::Connected(false), false, false, true),
            (DeviceProperty::Alias("Speaker".into()), false, false, true),
            (DeviceProperty::Paired(true), true, true, true),
            (DeviceProperty::Paired(false), true, true, true),
            (DeviceProperty::Uuids([AACP].into()), false, true, true),
            (DeviceProperty::Uuids(Default::default()), false, true, true),
            (DeviceProperty::Trusted(true), false, false, false),
        ] {
            let event = DeviceEvent::PropertyChanged(property);
            for (status, expected) in [
                (Some(Eligibility::Unpaired), unpaired),
                (Some(Eligibility::NoAacp), unsupported),
                (Some(Eligibility::Supported), supported),
                (None, supported),
            ] {
                assert_eq!(
                    device_change(event.clone(), status).await.is_some(),
                    expected,
                    "{event:?} for {status:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn media_disconnect_keeps_the_device_session_alive() {
        let events = event(DeviceProperty::Connected(false));
        assert!(
            disconnected(events, async || Ok(true), async || unreachable!())
                .now_or_never()
                .is_none()
        );
    }

    #[tokio::test]
    async fn unpairing_ends_the_session_even_if_connected() {
        let events = event(DeviceProperty::Paired(false));
        assert!(
            disconnected(events, async || Ok(true), async || unreachable!())
                .now_or_never()
                .is_some()
        );
    }

    #[tokio::test]
    async fn device_disconnect_can_follow_socket_closure() {
        let events = stream::once(async {
            tokio::task::yield_now().await;
            DeviceEvent::PropertyChanged(DeviceProperty::Connected(false))
        })
        .chain(stream::pending());
        let disconnect = disconnected(events, async || Ok(false), async || unreachable!());
        finish_after_read_error(anyhow::anyhow!("Channel closed"), disconnect)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn removing_a_media_interface_cannot_hide_a_channel_failure() {
        let events = stream::iter([DeviceEvent::PropertyChanged(DeviceProperty::Connected(
            false,
        ))]);
        let disconnect = disconnected(
            events.boxed(),
            async || Ok(true),
            async || Ok(stream::pending().boxed()),
        );
        let error = finish_after_read_error(anyhow::anyhow!("Channel closed"), disconnect)
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "Channel closed");
    }
}
