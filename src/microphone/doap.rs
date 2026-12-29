//! Experimental dictation on the connected pair's classic ATT bearer.
//! Protocol evidence, assumptions and limits are in docs/microphone.md.
mod discovery;
use anyhow::{Context, Result, ensure};
use discovery::discover;
use std::sync::atomic::{AtomicU8, Ordering};
use tokio::{
    sync::oneshot,
    task::JoinSet,
    time::{Duration, timeout},
};
use zeroize::Zeroizing;

#[cfg(test)]
type Channel = tokio::net::UnixDatagram;
#[cfg(not(test))]
type Channel = bluer::l2cap::SeqPacket;

const SETUP: Duration = Duration::from_secs(2);

// Only a complete discovery response can establish that a feature is missing.
#[derive(Debug)]
pub(super) struct Unsupported(&'static str);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

// Owned by one enabled input. Dropping the JoinSet cancels an outstanding
// connection or discovery, including when a reader leaves during setup.
pub(super) struct Preparation {
    reader: oneshot::Sender<()>,
    task: JoinSet<Result<Service>>,
}

impl Preparation {
    pub fn new(pair: bluer::Address) -> Self {
        let (reader, waiting) = oneshot::channel();
        let mut task = JoinSet::new();
        task.spawn(async move {
            let prepared = timeout(SETUP, async {
                #[cfg(not(test))]
                let socket = crate::bluetooth::dictation_channel(pair).await?;
                #[cfg(test)]
                let socket = tests::channel(pair)?;
                discover(socket).await
            })
            .await??;
            prepared.wait(waiting).await
        });
        Self { reader, task }
    }

    pub async fn for_reader(pair: bluer::Address, pending: Option<Self>) -> Result<Service> {
        // Discovery may have failed or the idle channel may have closed long
        // before this reader arrived. One fresh attempt shares its deadline.
        timeout(SETUP, async {
            if let Some(channel) = pending {
                match channel.take().await {
                    Ok(service) => return Ok(service),
                    Err(error) if error.is::<Unsupported>() => return Err(error),
                    Err(_) => {}
                }
            }
            Self::new(pair).take().await
        })
        .await?
    }

    async fn take(mut self) -> Result<Service> {
        let _ = self.reader.send(());
        self.task
            .join_next()
            .await
            .context("Missing dictation channel")??
    }
}

pub(super) struct Service {
    socket: Channel,
    start: u16,
    stop: u16,
    audio: u16,
    event: u16,
    state: AtomicU8,
}

pub(super) const MODE_ON: &[u8] = &[4, 0, 4, 0, 9, 0, 0x13, 1, 0, 0, 0];
pub(super) const MODE_OFF: &[u8] = &[4, 0, 4, 0, 9, 0, 0x13, 2, 0, 0, 0];

pub(super) enum Notification {
    Audio(Zeroizing<Vec<u8>>),
    Refused,
    End,
}

impl Service {
    const IDLE: u8 = 0;
    const STARTED: u8 = 1;
    const STALE: u8 = 2;

    #[cfg(test)]
    pub fn simulated() -> Result<(std::sync::Arc<Service>, Channel)> {
        let (socket, peer) = Channel::pair()?;
        Ok((
            std::sync::Arc::new(Service {
                socket,
                start: 283,
                stop: 286,
                audio: 289,
                event: 292,
                state: Self::IDLE.into(),
            }),
            peer,
        ))
    }

    // Respond to peer requests while idle. A queued notification, indication
    // or broken channel invalidates the prepared service before the handoff.
    async fn wait(self, reader: oneshot::Receiver<()>) -> Result<Self> {
        tokio::select! {
            biased;
            _ = read(&self.socket) => anyhow::bail!("Stale dictation channel"),
            result = reader => result?,
        }
        Ok(self)
    }

    pub async fn begin(&self) -> Result<()> {
        // The opening burst belongs to this reader only if it follows START.
        tokio::select! {
            biased;
            _ = self.next() => anyhow::bail!("Unexpected dictation before START"),
            () = tokio::time::sleep(Duration::from_millis(90)) => {}
        }
        let [lo, hi] = self.start.to_le_bytes();
        self.state.store(Self::STARTED, Ordering::Release);
        send(&self.socket, &[0x52, lo, hi, 1, 0]).await
    }

    // Audio carries a separate stream id. A stop or an end event also
    // terminates a recording that has not produced any audio yet.
    pub async fn next(&self) -> Result<Notification> {
        // begin also calls next before retrying a silent start on this channel.
        ensure!(
            self.state.load(Ordering::Acquire) != Self::STALE,
            "Stale dictation channel"
        );
        loop {
            let packet = read(&self.socket).await?;
            if changed_handles(&packet).is_some_and(|range| {
                [self.start, self.stop, self.audio, self.event]
                    .iter()
                    .any(|handle| range.contains(handle))
            }) {
                // The session still resets the mode over AACP. Do not send
                // ATT STOP to a handle that might now mean something else.
                self.state.store(Self::STALE, Ordering::Release);
                anyhow::bail!("Stale dictation channel");
            }
            if let Some(message) = self.notification(packet) {
                return Ok(message);
            }
        }
    }

    fn notification(&self, packet: Zeroizing<Vec<u8>>) -> Option<Notification> {
        let [0x1b, lo, hi, value @ ..] = packet.as_slice() else {
            return None;
        };
        let handle = u16::from_le_bytes([*lo, *hi]);
        if handle == self.audio {
            return Some(Notification::Audio(packet));
        }
        let end = match value {
            // Only reason 6 is reported as a transient refusal.
            [1, 0, 6] if handle == self.stop => Notification::Refused,
            [1, 0, _] if handle == self.stop => Notification::End,
            [1, 0, 3, 0] if handle == self.event => Notification::End,
            _ => return None,
        };
        self.state.store(Self::IDLE, Ordering::Release);
        Some(end)
    }

    #[cfg(not(test))]
    pub fn drained(&self) -> bool {
        let socket: &bluer::l2cap::Socket<Channel> = self.socket.as_ref();
        socket.input_buffer().is_ok_and(|bytes| bytes == 0)
    }

    #[cfg(test)]
    pub fn drained(&self) -> bool {
        rustix::io::ioctl_fionread(&self.socket).is_ok_and(|n| n == 0)
    }

    pub async fn stop(&self) -> Result<()> {
        if self.state.load(Ordering::Acquire) == Self::STARTED {
            let [lo, hi] = self.stop.to_le_bytes();
            send(&self.socket, &[0x52, lo, hi, 1, 0, 0]).await?;
            while matches!(self.next().await?, Notification::Audio(_)) {}
        }
        Ok(())
    }
}

async fn send(socket: &Channel, bytes: &[u8]) -> Result<()> {
    ensure!(socket.send(bytes).await? == bytes.len(), "Short ATT write");
    Ok(())
}

// We may still be discovering the table. Treat an indication with the
// two-handle Service Changed format as a possible invalidation.
fn changed_handles(packet: &[u8]) -> Option<std::ops::RangeInclusive<u16>> {
    let [0x1d, _, _, a, b, c, d] = packet else {
        return None;
    };
    let start = u16::from_le_bytes([*a, *b]);
    let end = u16::from_le_bytes([*c, *d]);
    (start != 0 && start <= end).then_some(start..=end)
}

// Handle the peer's own requests and indications throughout the exchange.
// Do not expose a server on this connection.
async fn read(socket: &Channel) -> Result<Zeroizing<Vec<u8>>> {
    let mut packet = Zeroizing::new(vec![0; 2583]);
    loop {
        let n = socket.recv(&mut packet).await?;
        ensure!(n > 0 && n < packet.len(), "Invalid ATT packet");
        match packet[0] {
            0x1d if n >= 3 => send(socket, &[0x1e]).await?,
            op @ (2 | 4 | 6 | 8 | 10 | 12 | 14 | 16 | 18 | 22 | 24 | 32) => {
                send(socket, &[1, op, 0, 0, 6]).await?;
                continue;
            }
            _ => {}
        }
        // An acknowledged indication can invalidate a prepared table.
        packet.truncate(n);
        return Ok(packet);
    }
}

#[cfg(test)]
#[path = "../../tests/common/dictation_service.rs"]
pub(super) mod tests;
