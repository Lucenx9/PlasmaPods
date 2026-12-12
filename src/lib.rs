//! AirPods AACP frames. Wire values follow LibrePods linux/rust (see NOTICE).
pub mod audio;
mod battery;
mod control;
mod models;
pub use control::Session;
pub use models::Model;
use serde::Serialize;

#[derive(Default, Debug, Serialize, PartialEq)]
pub struct Device {
    pub model: Option<Model>,
    pub headphones: bool,
    pub sent: std::collections::BTreeMap<&'static str, u8>,
    pub settings: std::collections::BTreeMap<&'static str, u8>,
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

    fn identify(&mut self, data: &[u8]) -> bool {
        let Some(number) = Model::information_number(data) else {
            return false;
        };
        let Some(model) = Model::lookup(number) else {
            return self.model.is_none();
        };
        if self.model.is_some_and(|current| current != model) {
            return false;
        }
        self.set_shape(model.headphones);
        self.model = Some(model);
        true
    }

    pub fn supports(&self, key: &str) -> bool {
        self.model
            .is_some_and(|model| model.controls.contains(&key))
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

    pub fn command(&self, key: &str, value: u8) -> Option<[u8; 11]> {
        if !self.supports(key) {
            return None;
        }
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
