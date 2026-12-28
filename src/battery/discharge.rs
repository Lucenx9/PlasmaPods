use crate::Device;
use std::time::Duration;

const MAX_GAP: u64 = 15 * 60;

#[derive(Default)]
pub struct Discharge([Trend; 2]);

impl Discharge {
    pub fn record(&mut self, device: &Device, now: Duration) {
        for (slot, trend) in self.0.iter_mut().enumerate() {
            if device.reported[slot] {
                let level = device.levels[slot].filter(|_| !device.on_power(slot));
                trend.observe(now, level);
            }
        }
    }

    pub fn next_expiry(&self, now: Duration) -> Option<Duration> {
        self.0
            .iter()
            .filter_map(|trend| {
                trend.estimate(now)?;
                Some(trend.latest?.0 + Duration::from_secs(MAX_GAP + 1))
            })
            .min()
    }

    /// Percentage points per hour and minutes remaining, using up to one hour.
    pub fn estimate(&self, slot: usize, now: Duration) -> Option<(u64, u64)> {
        self.0.get(slot)?.estimate(now)
    }
}

#[derive(Default)]
struct Trend {
    latest: Option<(Duration, u8)>,
    previous_at: Option<Duration>,
    samples: std::collections::VecDeque<(Duration, u8)>,
}

impl Trend {
    fn interval(&self, now: Duration, level: u8) -> Option<Duration> {
        let (time, previous) = self.latest?;
        if level > previous {
            return None;
        }
        now.checked_sub(time)
    }

    fn observe(&mut self, now: Duration, level: Option<u8>) {
        let Some(level) = level else {
            *self = Self::default();
            return;
        };
        match self.interval(now, level) {
            Some(Duration::ZERO) => {}
            Some(gap) if gap.as_secs() <= MAX_GAP => {
                self.previous_at = self.latest.map(|(at, _)| at);
            }
            _ => {
                self.samples.clear();
                self.previous_at = None;
            }
        }
        // Throttle the history window, but check every Reading for gaps and increases.
        self.latest = Some((now, level));
        self.samples
            .retain(|(time, _)| now - *time <= Duration::from_secs(3600));
        if self
            .samples
            .back()
            .is_none_or(|(time, _)| (now - *time).as_secs() >= 60)
        {
            self.samples.push_back((now, level));
        }
    }

    fn estimate(&self, now: Duration) -> Option<(u64, u64)> {
        let (end, level) = self.latest?;
        let &(start, initial) = self.samples.front()?;
        // A third Reading can fall between minute samples.
        if self.previous_at? <= start || now.checked_sub(end)?.as_secs() > MAX_GAP {
            return None;
        }
        let elapsed = (end - start).as_secs();
        let drop = u64::from(initial - level);
        if elapsed < 900 || drop < 3 {
            return None;
        }
        let rate = (drop * 3600 + elapsed / 2) / elapsed;
        let minutes = u64::from(level) * elapsed / (60 * drop);
        Some((rate, minutes))
    }
}
