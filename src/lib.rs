//! AirPods Pro 2 AACP frames. Wire values follow LibrePods linux/rust (see NOTICE).
pub mod audio;
mod control;
pub use control::Session;
use serde::Serialize;

#[derive(Default, Debug, Serialize, PartialEq)]
pub struct Device {
    pub sent: std::collections::BTreeMap<&'static str, u8>,
    pub settings: std::collections::BTreeMap<&'static str, u8>,
    pub worn: Option<u8>,
    pub levels: [Option<u8>; 3],
    pub charging: [bool; 3],
}

impl Device {
    pub fn receive(&mut self, frame: &[u8]) -> bool {
        match frame {
            [4, 0, 4, 0, 6, 0, a, b, ..] if *a <= 3 && *b <= 3 => {
                self.worn = Some(u8::from(*a == 0) + u8::from(*b == 0));
                true
            }
            [4, 0, 4, 0, 9, 0, id, value, _, _, _] => self.update(*id, *value),
            [4, 0, 4, 0, 4, 0, count, data @ ..] => self.batteries(*count, data),
            _ => false,
        }
    }

    fn batteries(&mut self, count: u8, data: &[u8]) -> bool {
        if !(1..=3).contains(&count) || data.len() != usize::from(count) * 5 {
            return false;
        }
        let mut levels = self.levels;
        let mut charging = self.charging;
        for entry in data.chunks_exact(5) {
            let Some(slot) = [4, 2, 8].iter().position(|&id| id == entry[0]) else {
                return false;
            };
            if matches!(entry[3], 1 | 2) && entry[2] <= 100 {
                levels[slot] = Some(entry[2]);
                charging[slot] = entry[3] == 1;
            } else {
                levels[slot] = None;
                charging[slot] = false;
            }
        }
        self.levels = levels;
        self.charging = charging;
        true
    }
}

enum Format {
    Flag,
    Number(u8, u8),
}
use Format::*;
const MODE: u8 = 0x0d;
const CONTROLS: &[(&str, u8, Format)] = &[
    ("mode", MODE, Number(1, 4)),
    ("conversation", 0x28, Flag),
    ("personal", 0x26, Flag),
    ("one", 0x1b, Flag),
    ("level", 0x2e, Number(0, 100)),
    ("microphone", 1, Number(0, 2)),
    ("hold", 0x18, Number(0, 2)),
    ("allowOff", 0x34, Flag),
];

impl Device {
    pub fn mark_sent(&mut self, key: &str, value: u8) {
        if let Some((name, _, _)) = CONTROLS.iter().find(|c| c.0 == key && key != "mode") {
            self.sent.insert(name, value);
        }
    }

    pub fn available_modes(&self) -> Vec<u8> {
        let single = self.worn == Some(1);
        let reduced = single && self.settings.get("one") != Some(&1);
        let mut modes = vec![3];
        if !reduced {
            modes.extend([2, 4]);
        }
        if self.settings.get("allowOff") != Some(&0) {
            modes.push(1);
        }
        modes
    }

    pub fn command(&self, key: &str, value: u8) -> Option<[u8; 11]> {
        if key == "mode" && !self.available_modes().contains(&value) {
            return None;
        }
        let (_, id, format) = CONTROLS.iter().find(|c| c.0 == key)?;
        let byte = match format {
            Flag if value <= 1 => 2 - value,
            Number(min, max) if (*min..=*max).contains(&value) => value,
            _ => return None,
        };
        Some([4, 0, 4, 0, 9, 0, *id, byte, 0, 0, 0])
    }

    fn update(&mut self, code: u8, byte: u8) -> bool {
        let Some((key, _, format)) = CONTROLS.iter().find(|c| c.1 == code) else {
            return false;
        };
        let value = match format {
            Flag if (1..=2).contains(&byte) => 2 - byte,
            Number(min, max) if (*min..=*max).contains(&byte) => byte,
            _ => return false,
        };
        self.sent.remove(key);
        self.settings.insert(key, value);
        true
    }
}
