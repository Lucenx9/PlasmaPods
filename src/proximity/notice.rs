use super::{
    readings::{Observation, since_boot},
    wear::Wear,
    wire::Reading,
};
use bluer::Address;
use std::collections::{HashMap, VecDeque};
use tokio::time::{Duration, Instant, timeout};
use zbus::{Connection, Variant};

const SIGHTING_GAP: Duration = Duration::from_secs(90);
const DEFERRED_CONNECT_WINDOW: Duration = Duration::from_secs(120);

pub struct Popup<'a> {
    pub bus: &'a Connection,
    pub language: u8,
    pub name: &'a str,
    pub connect_generation: Option<u64>,
}

struct PendingConnect {
    generation: u64,
    started: Duration,
}

impl PendingConnect {
    fn valid_at(&self, report: Observation<'_>) -> bool {
        // This clock keeps running during suspend, so a long sleep cannot extend the window.
        report.since_boot.saturating_sub(self.started) < DEFERRED_CONNECT_WINDOW
    }
}

#[derive(Default)]
pub struct History {
    last_seen: Option<(Instant, Duration)>,
    pending_connect: Option<PendingConnect>,
    last_attempt: Option<Duration>,
    attempted: VecDeque<Address>,
    wear: Wear,
}

impl History {
    pub fn disconnected(&mut self) {
        self.last_seen = Some((Instant::now(), since_boot()));
        self.pending_connect = None;
        self.wear.disconnected();
    }

    /// An unchanged advertisement arrived. It keeps a sighting going but never starts one.
    pub fn heard(&mut self, now: Instant, since_boot: Duration) {
        if let Some((seen, boot)) = &mut self.last_seen
            && since_boot.saturating_sub(*boot) < SIGHTING_GAP
        {
            (*seen, *boot) = (now, since_boot);
        }
    }

    pub async fn nearby(
        &mut self,
        popup: &Popup<'_>,
        addr: Address,
        observation: Observation<'_>,
    ) -> bool {
        let fresh = self.starts_sighting(observation);
        if !fresh && !observation.live {
            // BlueZ may replay ManufacturerData after a restart or address change.
            // Even on a new address, wait for a live update before acting.
            return false;
        }
        self.last_seen = Some((observation.observed_at, observation.since_boot));
        let put_on = self.wear.put_on(observation, popup.connect_generation);
        let permission = popup
            .connect_generation
            .filter(|_| put_on == Some(true) && observation.reading.free);
        if fresh {
            // The notice can be interrupted, so never store an attempt that going on cancels.
            let generation = popup.connect_generation.filter(|_| put_on.is_none());
            self.pending_connect = generation.map(|generation| PendingConnect {
                generation,
                started: observation.since_boot,
            });
            self.wear.start(permission);
            popup.show(observation.reading).await;
        }
        if put_on.is_some() {
            self.worn(permission, addr, observation)
        } else {
            (fresh || observation.reading.lid_open)
                && self.opened(popup.connect_generation, addr, observation)
        }
    }

    fn opened(&mut self, permission: Option<u64>, addr: Address, report: Observation<'_>) -> bool {
        report.reading.free
            && self.take_pending(permission, report)
            && self.reserve(addr, report.since_boot)
    }

    /// Going on is a new action, so the cooldown and address of earlier attempts do not
    /// block it. It also settles an attempt still waiting for the pair to be free.
    fn worn(&mut self, permission: Option<u64>, addr: Address, report: Observation<'_>) -> bool {
        self.pending_connect = None;
        let connect = permission.is_some() && self.wear.reserve(report.since_boot);
        if connect {
            self.attempt(addr, report.since_boot);
        }
        connect
    }

    fn starts_sighting(&self, report: Observation<'_>) -> bool {
        self.last_seen.is_none_or(|(seen, since_boot)| {
            // Only a live report proves that the pair is still nearby after a suspend.
            let gap = if report.live {
                report.since_boot.saturating_sub(since_boot)
            } else {
                report.observed_at.duration_since(seen)
            };
            gap >= SIGHTING_GAP
        })
    }

    fn take_pending(&mut self, current: Option<u64>, report: Observation<'_>) -> bool {
        self.pending_connect
            .take()
            .is_some_and(|pending| current == Some(pending.generation) && pending.valid_at(report))
    }

    fn reserve(&mut self, addr: Address, since_boot: Duration) -> bool {
        let cooling_down = self
            .last_attempt
            .is_some_and(|t| since_boot.saturating_sub(t) < Duration::from_secs(120));
        if self.attempted.contains(&addr) || cooling_down {
            return false;
        }
        self.attempt(addr, since_boot);
        true
    }

    // BLE provides no authenticated counter. A sighting never retries a recent private address.
    fn attempt(&mut self, addr: Address, since_boot: Duration) {
        self.last_attempt = Some(since_boot);
        self.attempted.retain(|known| *known != addr);
        self.attempted.push_front(addr);
        self.attempted.truncate(64);
    }
}

fn italian(language: u8) -> bool {
    language == 2 || (language == 0 && plasmapods::audio::italian_session())
}

impl Popup<'_> {
    async fn show(&self, reading: &Reading) {
        let (title, labels, charging) = if italian(self.language) {
            (
                "AirPods nelle vicinanze",
                ["Sinistro", "Destro", "Custodia"],
                "in carica",
            )
        } else {
            ("AirPods nearby", ["Left", "Right", "Case"], "charging")
        };
        let mut lines = vec![
            self.name
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
        ];
        for (label, level) in labels.into_iter().zip(reading.levels) {
            if let Some((percent, powered)) = level {
                let mut line = format!("{label} {percent}%");
                if powered {
                    line.push_str(&format!(" ({charging})"))
                }
                lines.push(line);
            }
        }
        send(self.bus, title, &lines.join("\n")).await;
    }
}

async fn send(bus: &Connection, title: &str, body: &str) {
    let hints = HashMap::from([("transient", Variant::Bool(true))]);
    let params = (
        "PlasmaPods",
        0_u32,
        "audio-headphones",
        title,
        body,
        Vec::<String>::new(),
        hints,
        6000_i32,
    );
    let request = bus.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &params,
    );
    let _ = timeout(Duration::from_secs(2), request).await;
}
pub async fn status(bus: &Connection, language: u8, en: &str, it: &str) {
    send(bus, "PlasmaPods", if italian(language) { it } else { en }).await;
}
