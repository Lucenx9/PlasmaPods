//! AirPods AACP frames. Wire values follow LibrePods linux/rust (see NOTICE).
pub mod audio;
mod battery;
mod control;
mod models;
pub use control::Session;
pub use models::{Design, Model};
use serde::Serialize;

#[derive(Default, Debug, Serialize, PartialEq)]
pub struct Device {
    pub model: Option<Model>,
    pub firmware: Option<String>,
    #[serde(skip)]
    pub details: models::Details,
    pub headphones: bool,
    pub sent: std::collections::BTreeMap<&'static str, u8>,
    pub settings: std::collections::BTreeMap<&'static str, u8>,
    pub stem: bool,
    pub worn: Option<u8>,
    pub levels: [Option<u8>; 3],
    pub charging: [bool; 3],
}

impl Device {
    pub fn receive(&mut self, frame: &[u8]) -> bool {
        match frame {
            [4, 0, 4, 0, 0x1d, 0, _, _, _, _, _, data @ ..] => self.identify(data),
            [4, 0, 4, 0, 6, 0, a, b, ..] if *a <= 3 && *b <= 3 => {
                self.worn = Some(u8::from(*a == 0) + u8::from(*b == 0));
                true
            }
            [4, 0, 4, 0, 9, 0, id, value, _, _, _] => self.update(*id, *value),
            [4, 0, 4, 0, 4, 0, count, data @ ..] => self.batteries(*count, data),
            _ => false,
        }
    }

    pub fn supports(&self, key: &str) -> bool {
        self.model
            .is_some_and(|model| model.controls.contains(&key))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Double,
    Triple,
}

enum Format {
    Stem,
    Flag,
    Number(u8, u8),
}
use Format::*;
const MODE: u8 = 0x0d;
const CONTROLS: &[(&str, u8, Format)] = &[
    ("stem", 0x39, Stem),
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
    pub fn conversation(&self, frame: &[u8], limit: u8) -> Option<u8> {
        if limit == 0 || !self.supports("conversation") {
            return None;
        }
        match frame {
            [4, 0, 4, 0, 0x4b, 0, _, _, _, 1 | 3] => Some(limit),
            [4, 0, 4, 0, 0x4b, 0, _, _, _, 2] => Some(((u16::from(limit) * 3 / 5) as u8).max(1)),
            [4, 0, 4, 0, 0x4b, 0, _, _, _, 4 | 6 | 7] => Some(100),
            _ => None,
        }
    }

    pub fn press(&self, frame: &[u8]) -> Option<Press> {
        if !self.stem || !self.supports("stem") {
            return None;
        }
        match frame {
            [4, 0, 4, 0, 0x19, 0, 6, 1 | 2, ..] => Some(Press::Double),
            [4, 0, 4, 0, 0x19, 0, 7, 1 | 2, ..] => Some(Press::Triple),
            _ => None,
        }
    }

    pub fn mark_sent(&mut self, key: &str, value: u8) {
        if key == "stem" {
            self.stem = value == 1;
            return;
        }
        if let Some((name, _, _)) = CONTROLS.iter().find(|c| c.0 == key && key != "mode") {
            self.sent.insert(name, value);
        }
    }

    pub fn command(&self, key: &str, value: u8) -> Option<[u8; 11]> {
        if !self.supports(key) {
            return None;
        }
        if key == "mode" && !self.available_modes().contains(&value) {
            return None;
        }
        let (_, id, format) = CONTROLS.iter().find(|c| c.0 == key)?;
        let byte = format.encode(value)?;
        Some([4, 0, 4, 0, 9, 0, *id, byte, 0, 0, 0])
    }
}

impl Format {
    fn encode(&self, value: u8) -> Option<u8> {
        Some(match self {
            Stem if value <= 1 => 6 * value,
            Flag if value <= 1 => 2 - value,
            Number(min, max) if (*min..=*max).contains(&value) => value,
            _ => return None,
        })
    }
}
impl Device {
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
