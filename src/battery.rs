use crate::Device;

struct Reading {
    slot: usize,
    level: Option<u8>,
    charging: bool,
}

impl Reading {
    fn parse(entry: &[u8], components: &[u8]) -> Option<Self> {
        let slot = components.iter().position(|&id| id == entry[0])?;
        let valid = matches!(entry[3], 1 | 2) && entry[2] <= 100;
        Some(Self {
            slot,
            level: valid.then_some(entry[2]),
            charging: valid && entry[3] == 1,
        })
    }
}

impl Device {
    pub(crate) fn set_shape(&mut self, headphones: bool) {
        if self.headphones != headphones {
            self.headphones = headphones;
            self.levels = [None; 3];
            self.charging = [false; 3];
        }
    }

    pub(crate) fn batteries(&mut self, count: u8, data: &[u8]) -> bool {
        if !(1..=3).contains(&count) || data.len() != usize::from(count) * 5 {
            return false;
        }
        let headphones = matches!(data, [1, _, _, _, _]);
        if self
            .model
            .is_some_and(|model| model.headphones != headphones)
        {
            return false;
        }
        let components: &[u8] = if headphones { &[1] } else { &[4, 2, 8] };
        // A bad component invalidates the entire report, including any shape change.
        let readings: Option<Vec<_>> = data
            .chunks_exact(5)
            .map(|entry| Reading::parse(entry, components))
            .collect();
        let Some(readings) = readings else {
            return false;
        };
        self.set_shape(headphones);
        for reading in readings {
            self.levels[reading.slot] = reading.level;
            self.charging[reading.slot] = reading.charging;
        }
        true
    }
}
