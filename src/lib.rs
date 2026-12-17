//! AirPods AACP frames. Wire values follow LibrePods linux/rust (see NOTICE).
pub mod audio;
mod battery;
mod control;
mod models;
pub use battery::Discharge;
pub use control::Session;
pub use models::{Design, Model};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Position {
    InEar,
    OutOfEar,
    InCase,
    Disconnected,
}

impl Position {
    fn parse(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::InEar),
            1 => Some(Self::OutOfEar),
            2 => Some(Self::InCase),
            3 => Some(Self::Disconnected),
            _ => None,
        }
    }
}

#[derive(Default, Debug, Serialize, PartialEq)]
pub struct Device {
    pub model: Option<Model>,
    pub firmware: Option<String>,
    pub extra_firmware: [Option<String>; 3],
    #[serde(skip)]
    pub details: models::Details,
    pub headphones: bool,
    pub sent: std::collections::BTreeMap<&'static str, u8>,
    pub settings: std::collections::BTreeMap<&'static str, u8>,
    #[serde(skip)]
    pub superseded_conversation_on: bool,
    /// Earlier writes still awaiting a reply, indexed by decoded permission (0 or 1).
    #[serde(skip)]
    pub superseded_allow_off: [u8; 2],
    pub stem: bool,
    pub worn: Option<u8>,
    /// AACP reports primary and secondary. Their physical sides can swap.
    pub positions: Option<[Position; 2]>,
    pub levels: [Option<u8>; 3],
    pub charging: [bool; 3],
    pub optimized: [bool; 3],
    /// Components in the most recent report, excluding cached readings.
    #[serde(skip)]
    pub reported: [bool; 3],
}

impl Device {
    pub fn receive(&mut self, frame: &[u8]) -> bool {
        match frame {
            [4, 0, 4, 0, 0x1d, 0, _, _, _, _, _, data @ ..] => self.identify(data),
            [4, 0, 4, 0, 6, 0, a, b, ..] => {
                let (Some(primary), Some(secondary)) = (Position::parse(*a), Position::parse(*b))
                else {
                    return false;
                };
                self.positions = Some([primary, secondary]);
                self.worn = Some(
                    u8::from(primary == Position::InEar) + u8::from(secondary == Position::InEar),
                );
                true
            }
            [4, 0, 4, 0, 9, 0, id, a, b, _, _] => self.update(*id, [*a, *b]),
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
    Chime,
    Calls,
    Cycle,
    Stem,
    Flag,
    Number(u8, u8),
}
use Format::*;
const MODE: u8 = 0x0d;
const CONTROLS: &[(&str, u8, Format)] = &[
    ("microphone", 0x01, Number(0, 2)),
    ("mode", MODE, Number(1, 4)),
    ("press", 0x17, Number(0, 2)),
    ("hold", 0x18, Number(0, 2)),
    ("cycle", 0x1a, Cycle),
    ("one", 0x1b, Flag),
    ("crown", 0x1c, Flag),
    ("chime", 0x1f, Chime),
    // Android AccessibilitySettingsScreen sends 1–3, unlike the older protocol table.
    ("swipeInterval", 0x23, Number(1, 3)),
    ("calls", 0x24, Calls),
    ("swipe", 0x25, Flag),
    ("personal", 0x26, Flag),
    ("conversation", 0x28, Flag),
    ("level", 0x2e, Number(0, 100)),
    ("allowOff", 0x34, Flag),
    ("stem", 0x39, Stem),
    ("optimized", 0x3b, Flag),
];

impl Device {
    /// An explicit Off takes effect immediately, even before a setting report.
    pub fn conversation_disabled(&self) -> bool {
        self.sent
            .get("conversation")
            .or_else(|| self.settings.get("conversation"))
            == Some(&0)
    }

    pub fn conversation(&self, frame: &[u8], limit: u8) -> Option<u8> {
        let policy = audio::ConversationPolicy {
            volume: limit,
            ..Default::default()
        };
        policy.speech(self, frame).map(|speech| speech.limit)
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
            let previous = self.sent.insert(name, value);
            if key == "conversation" {
                self.superseded_conversation_on = previous == Some(1) && value == 0;
            }
            if key == "allowOff"
                && let Some(old @ 0..=1) = previous
            {
                let count = &mut self.superseded_allow_off[usize::from(old)];
                *count = count.saturating_add(1);
            }
        }
    }

    pub fn validate_settings(settings: &mut std::collections::BTreeMap<String, u8>) {
        settings.retain(|key, value| {
            let Some((_, _, format)) = CONTROLS.iter().find(|c| c.0 == key) else {
                return false;
            };
            format.encode(*value).is_some()
        });
    }

    pub fn command(&self, key: &str, value: u8) -> Option<[u8; 11]> {
        if !self.supports(key) {
            return None;
        }
        if key == "optimized" && !self.settings.contains_key(key) {
            return None;
        }
        if key == "mode" && !self.available_modes().contains(&value) {
            return None;
        }
        if key == "cycle" && value & !self.cycle_mask() != 0 {
            return None;
        }
        let (_, id, format) = CONTROLS.iter().find(|c| c.0 == key)?;
        let [a, b] = format.encode(value)?;
        Some([4, 0, 4, 0, 9, 0, *id, a, b, 0, 0])
    }
}

impl Format {
    fn encode(&self, value: u8) -> Option<[u8; 2]> {
        // LibrePods Android writes both data bytes for tones and in-call gestures.
        match (self, value) {
            (Chime, 0..=100) => Some([value, 0x50]),
            (Calls, 0..=1) => Some([0, 3 - value]),
            _ => self.single_byte(value).map(|byte| [byte, 0]),
        }
    }

    fn single_byte(&self, value: u8) -> Option<u8> {
        Some(match self {
            Cycle if value <= 15 && value.count_ones() >= 2 => value,
            Stem if value <= 1 => 6 * value,
            Flag if value <= 1 => 2 - value,
            Number(min, max) if (*min..=*max).contains(&value) => value,
            _ => return None,
        })
    }

    fn decode(&self, bytes: [u8; 2]) -> Option<u8> {
        match (self, bytes) {
            (Chime, [volume @ 0..=100, 0x50 | 0]) => Some(volume),
            (Calls, [0, action @ 2..=3]) => Some(3 - action),
            (Flag, [byte @ 1..=2, 0]) => Some(2 - byte),
            (Number(..) | Cycle, [value, 0]) => self.encode(value).map(|_| value),
            _ => None,
        }
    }
}

impl Device {
    fn update(&mut self, code: u8, bytes: [u8; 2]) -> bool {
        let Some((key, _, format)) = CONTROLS.iter().find(|c| c.1 == code) else {
            return false;
        };
        let Some(value) = format.decode(bytes) else {
            return false;
        };
        self.settings.insert(key, value);
        // AACP has no request ID. In an On → Off → On burst the first On
        // can still belong to the first write. Keep the latest choice pending
        // until a report cannot be accounted for by an earlier write.
        if *key == "allowOff" {
            let earlier = &mut self.superseded_allow_off[usize::from(value)];
            if *earlier > 0 {
                *earlier -= 1;
                return true;
            }
            self.superseded_allow_off = [0; 2];
        }
        // After a quick On → Off, the first On can answer the earlier command.
        // Keep Off pending for readback, but accept the next report either way.
        let reversed =
            *key == "conversation" && std::mem::take(&mut self.superseded_conversation_on);
        if !reversed || value != 1 {
            self.sent.remove(key);
        }
        true
    }
}
