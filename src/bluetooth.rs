use anyhow::{Context, Result, bail, ensure};
use bluer::{
    AddressType, Device, Session, Uuid,
    l2cap::{SeqPacket, SocketAddr},
};
use tokio::time::{Duration, sleep, timeout};

const AACP: Uuid = Uuid::from_u128(0x74ec2172_0bad_4d01_8f77_997b2be0722a);
const HELLO: &[u8] = &[0, 0, 4, 0, 1, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const FEATURES: &[u8] = &[4, 0, 4, 0, 0x4d, 0, 0xff, 0, 0, 0, 0, 0, 0, 0];
const NOTIFY: &[u8] = &[4, 0, 4, 0, 0x0f, 0, 0xff, 0xff, 0xff, 0xff];

pub enum Found {
    RadioOff,
    Unpaired,
    Paired(Device),
    Connected(Device),
}

pub async fn discover() -> Result<Found> {
    let adapter = Session::new().await?.default_adapter().await?;
    if !adapter.is_powered().await? {
        return Ok(Found::RadioOff);
    }
    let mut found = Found::Unpaired;
    for address in adapter.device_addresses().await? {
        let device = adapter.device(address)?;
        if !device.is_paired().await.unwrap_or(false) {
            continue;
        }
        let uuids = device.uuids().await.ok().flatten().unwrap_or_default();
        if !uuids.contains(&AACP) {
            continue;
        }
        if device.is_connected().await? {
            return Ok(Found::Connected(device));
        }
        found = Found::Paired(device);
    }
    Ok(found)
}

pub struct Link {
    pub device: Device,
    socket: SeqPacket,
}
impl Link {
    pub async fn open(device: Device) -> Result<Self> {
        let address = SocketAddr::new(device.address(), AddressType::BrEdr, 0x1001);
        let link = Self {
            device,
            socket: SeqPacket::connect(address).await?,
        };
        link.send(HELLO).await?;
        sleep(Duration::from_millis(300)).await;
        link.subscribe().await?;
        Ok(link)
    }
    pub async fn subscribe(&self) -> Result<()> {
        self.send(FEATURES).await?;
        sleep(Duration::from_millis(300)).await;
        self.send(NOTIFY).await?;
        self.send(&[4, 0, 4, 0, 0x29, 0, 255, 255, 255, 255, 255, 255, 255, 255])
            .await
    }
    pub async fn send(&self, frame: &[u8]) -> Result<()> {
        for attempt in 0..5 {
            match timeout(Duration::from_secs(2), self.socket.send(frame))
                .await
                .context("Invio scaduto")?
            {
                Ok(n) => {
                    ensure!(n == frame.len(), "Invio incompleto");
                    return Ok(());
                }
                Err(e) if e.raw_os_error() == Some(107) && attempt < 4 => {
                    sleep(Duration::from_millis(150)).await
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("Canale non disponibile")
    }
    pub async fn receive(&self, buf: &mut [u8]) -> Result<usize> {
        let n = self.socket.recv(buf).await?;
        ensure!(n != 0, "Canale chiuso");
        Ok(n)
    }
}
