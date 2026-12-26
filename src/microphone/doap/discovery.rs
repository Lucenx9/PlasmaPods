use super::{Channel, Service, read, send};
use anyhow::{Context, Result, bail, ensure};
use zeroize::Zeroizing;

// Supported codecs, selection, start, stop, data and events in ATT byte order.
// Identifiers reported in Pods 1.0.12. Handles are connection specific.
const UUIDS: [u128; 6] = [
    0xf195_b8fb_a9e2_4401_858b_2f87_a069_28a8,
    0xe1f9_b835_7e47_413d_af94_c68e_574b_8f7e,
    0xa08c_e5ef_698a_42a2_b980_7f3a_c00b_3845,
    0x6288_ea2d_7b89_47ad_890b_9fa6_bf3c_fc58,
    0x3f1c_161d_6473_4746_91f5_6d27_6107_80c6,
    0xc7c6_947d_3165_4bcb_8eaf_b328_896c_b531,
];

#[derive(Default, Copy, Clone)]
struct Characteristic {
    value: u16,
    end: u16,
}

struct Discovery {
    socket: Channel,
    remaining: u8,
}

// A following declaration ends the previous value's descriptor range.
fn declaration(
    table: &mut [Characteristic; 6],
    previous: Option<usize>,
    row: &[u8],
) -> Result<Option<usize>> {
    if let Some(i) = previous {
        table[i].end = number(row) - 1;
    }
    let slot = UUIDS.iter().position(|id| id.to_le_bytes() == row[5..]);
    if let Some(i) = slot {
        ensure!(table[i].value == 0, "Ambiguous dictation characteristic");
        table[i] = Characteristic {
            value: number(&row[3..]),
            end: u16::MAX,
        };
    }
    Ok(slot)
}

impl Discovery {
    async fn request(&mut self, packet: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        self.remaining = self
            .remaining
            .checked_sub(1)
            .context("ATT discovery limit")?;
        send(&self.socket, packet).await?;
        loop {
            let reply = read(&self.socket).await?;
            ensure!(
                super::changed_handles(&reply).is_none(),
                "Stale dictation channel"
            );
            if !matches!(reply[0], 0x1b | 0x1d) {
                return Ok(reply);
            }
        }
    }

    async fn characteristics(&mut self) -> Result<[Characteristic; 6]> {
        let mut table = [Characteristic::default(); 6];
        let mut previous: Option<usize> = None;
        let mut from = 1u16;
        let mut last_value = 0;
        loop {
            let [lo, hi] = from.to_le_bytes();
            let reply = self.request(&[8, lo, hi, 255, 255, 3, 40]).await?;
            if reply.as_slice() == [1, 8, lo, hi, 10] {
                break;
            }
            let [9, size @ (7 | 21), entries @ ..] = reply.as_slice() else {
                bail!("Invalid characteristic list")
            };
            for row in rows(entries, *size as usize)? {
                let handle = number(row);
                let value = number(&row[3..]);
                ensure!(
                    handle >= from && handle > last_value && value > handle,
                    "Unordered characteristic"
                );
                previous = declaration(&mut table, previous, row)?;
                last_value = value;
                from = handle + 1;
            }
        }
        ensure!(table.iter().all(|c| c.value != 0), "No dictation service");
        Ok(table)
    }

    async fn notification(&mut self, entry: Characteristic) -> Result<u16> {
        let mut last = entry.value;
        let [a, b] = entry.end.to_le_bytes();
        while last < entry.end {
            let [lo, hi] = (last + 1).to_le_bytes();
            let reply = self.request(&[4, lo, hi, a, b]).await?;
            let [5, kind @ (1 | 2), data @ ..] = reply.as_slice() else {
                bail!("Missing notification descriptor")
            };
            for row in rows(data, if *kind == 1 { 4 } else { 18 })? {
                let handle = number(row);
                ensure!(
                    handle > last && handle <= entry.end,
                    "Invalid descriptor range"
                );
                if row[2..] == [2, 41] {
                    return Ok(handle);
                }
                last = handle;
            }
        }
        bail!("Missing notification descriptor")
    }
}

fn rows(bytes: &[u8], size: usize) -> Result<std::slice::ChunksExact<'_, u8>> {
    ensure!(
        !bytes.is_empty() && bytes.len().is_multiple_of(size),
        "Incomplete ATT list"
    );
    Ok(bytes.chunks_exact(size))
}

fn number(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn offers_opus(bytes: &[u8]) -> Option<bool> {
    let [11, count, entries @ ..] = bytes else {
        return None;
    };
    let mut streams = entries;
    let mut supported = false;
    for _ in 0..*count {
        let ([lo, hi, len], rest) = streams.split_first_chunk::<3>()?;
        let (mut list, tail) = rest.split_at_checked(*len as usize)?;
        streams = tail;
        while !list.is_empty() {
            let ([codec, size], properties) = list.split_first_chunk::<2>()?;
            list = properties.get(*size as usize..)?;
            supported |= [*lo, *hi, *codec] == [1, 0, 7];
        }
    }
    streams.is_empty().then_some(supported)
}

pub(super) struct Prepared {
    socket: Channel,
    handles: [u16; 6],
    subscriptions: [u16; 4],
}

pub(super) async fn discover(socket: Channel) -> Result<Prepared> {
    let mut search = Discovery {
        socket,
        remaining: 128,
    };
    let table = search.characteristics().await?;
    let mut subscriptions = [0u16; 4];
    for (out, entry) in subscriptions.iter_mut().zip(&table[2..]) {
        *out = search.notification(*entry).await?;
    }
    let handles = table.map(|c| c.value);
    let [lo, hi] = handles[0].to_le_bytes();
    let codecs = search.request(&[10, lo, hi]).await?;
    ensure!(offers_opus(&codecs) == Some(true), "No dictation Opus");
    Ok(Prepared {
        socket: search.socket,
        handles,
        subscriptions,
    })
}

impl Prepared {
    // Continue answering the peer while idle. Never carry unsolicited packets
    // or a broken channel into a new recording.
    pub(super) async fn wait(self, reader: tokio::sync::oneshot::Receiver<()>) -> Result<Self> {
        tokio::select! {
            biased;
            _ = read(&self.socket) => bail!("Stale dictation channel"),
            result = reader => result?,
        }
        Ok(self)
    }

    pub(super) async fn subscribe(self) -> Result<Service> {
        for handle in self.subscriptions {
            let [lo, hi] = handle.to_le_bytes();
            // Once prepared, even an intervening notification is unexpected.
            send(&self.socket, &[18, lo, hi, 1, 0]).await?;
            let reply = read(&self.socket).await?;
            ensure!(reply.as_slice() == [19], "Notification refused");
        }
        let socket = self.socket;
        let [_, select, start, stop, audio, event] = self.handles;
        let [lo, hi] = select.to_le_bytes();
        send(&socket, &[82, lo, hi, 1, 1, 0, 7]).await?;
        Ok(Service {
            socket,
            start,
            stop,
            audio,
            event,
            state: Service::IDLE.into(),
        })
    }
}
