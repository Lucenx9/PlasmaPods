use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Design {
    Classic,
    Third,
    Open,
    Pro,
    Pro3,
    Max,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Model {
    pub name: &'static str,
    pub number: &'static str,
    pub controls: &'static [&'static str],
    pub headphones: bool,
    pub design: Design,
}

const BASIC: &[&str] = &["microphone"];
const STEM: &[&str] = &["microphone", "press", "hold", "calls", "chime"];
const OPEN: &[&str] = &["microphone", "press", "hold", "calls", "chime", "sleep"];
const PRO: &[&str] = &[
    "microphone",
    "press",
    "hold",
    "calls",
    "chime",
    "one",
    "mode",
    "cycle",
];
const ADAPTIVE: &[&str] = &[
    "microphone",
    "press",
    "hold",
    "calls",
    "chime",
    "sleep",
    "one",
    "mode",
    "cycle",
    "level",
    "conversation",
    "personal",
    "stem",
];
const ADAPTIVE_SWIPE: &[&str] = &[
    "microphone",
    "press",
    "hold",
    "calls",
    "chime",
    "sleep",
    "one",
    "mode",
    "cycle",
    "level",
    "conversation",
    "personal",
    "stem",
    "swipe",
    "swipeInterval",
];
const PRO_ADAPTIVE: &[&str] = &[
    "microphone",
    "press",
    "hold",
    "calls",
    "chime",
    "sleep",
    "one",
    "mode",
    "cycle",
    "level",
    "conversation",
    "personal",
    "stem",
    "swipe",
    "swipeInterval",
    "allowOff",
];
const MAX: &[&str] = &["press", "hold", "calls", "chime", "crown", "mode", "cycle"];
const MAX_ADAPTIVE: &[&str] = &[
    "press",
    "hold",
    "calls",
    "chime",
    "crown",
    "mode",
    "cycle",
    "level",
    "conversation",
    "personal",
    "sleep",
];

struct Family {
    name: &'static str,
    numbers: &'static [&'static str],
    controls: &'static [&'static str],
    design: Design,
}

const FAMILIES: &[Family] = &[
    Family {
        name: "AirPods 1",
        numbers: &["A1523", "A1722"],
        controls: BASIC,
        design: Design::Classic,
    },
    Family {
        name: "AirPods 2",
        numbers: &["A2032", "A2031"],
        controls: BASIC,
        design: Design::Classic,
    },
    Family {
        name: "AirPods 3",
        numbers: &["A2565", "A2564"],
        controls: STEM,
        design: Design::Third,
    },
    Family {
        name: "AirPods 4",
        numbers: &["A3053", "A3050", "A3054"],
        controls: OPEN,
        design: Design::Open,
    },
    Family {
        name: "AirPods 4 (ANC)",
        numbers: &["A3056", "A3055", "A3057"],
        controls: ADAPTIVE,
        design: Design::Open,
    },
    Family {
        name: "AirPods 5",
        numbers: &["A3531", "A3532", "A3533"],
        controls: ADAPTIVE,
        design: Design::Open,
    },
    Family {
        name: "AirPods 5 with Wireless Charging Case",
        numbers: &["A3439", "A3440", "A3441"],
        controls: ADAPTIVE_SWIPE,
        design: Design::Open,
    },
    Family {
        name: "AirPods Pro 1",
        numbers: &["A2084", "A2083"],
        controls: PRO,
        design: Design::Pro,
    },
    Family {
        name: "AirPods Pro 2",
        numbers: &["A2931", "A2699", "A2698", "A3047", "A3048", "A3049"],
        controls: PRO_ADAPTIVE,
        design: Design::Pro,
    },
    Family {
        name: "AirPods Pro 3",
        numbers: &["A3063", "A3064", "A3065"],
        controls: PRO_ADAPTIVE,
        design: Design::Pro3,
    },
    Family {
        name: "AirPods Max 1",
        numbers: &["A2096", "A3184"],
        controls: MAX,
        design: Design::Max,
    },
    Family {
        name: "AirPods Max 2",
        numbers: &["A3454"],
        controls: MAX_ADAPTIVE,
        design: Design::Max,
    },
];

impl Model {
    pub fn lookup(number: &str) -> Option<Self> {
        FAMILIES.iter().find_map(|family| {
            let number = family.numbers.iter().find(|&&n| n == number)?;
            Some(Self {
                name: family.name,
                number,
                controls: family.controls,
                headphones: family.design == Design::Max,
                design: family.design,
            })
        })
    }
}

#[derive(Default, PartialEq)]
pub struct Details {
    pub alias: Option<String>,
    pub serials: [Option<String>; 3],
}

impl std::fmt::Debug for Details {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Details [private]")
    }
}

fn field(bytes: &[u8]) -> Option<&str> {
    let value = std::str::from_utf8(bytes.strip_suffix(&[0])?).ok()?.trim();
    (!value.is_empty() && !value.chars().any(char::is_control)).then_some(value)
}

impl crate::Device {
    pub(crate) fn identify(&mut self, data: &[u8]) -> bool {
        let fields: Vec<_> = data.split_inclusive(|b| *b == 0).take(10).collect();
        let read = |i: usize| field(fields.get(i)?);
        let (Some(number), Some(_)) = (read(1), read(2)) else {
            return false;
        };
        let Some(model) = Model::lookup(number) else {
            return self.model.is_none();
        };
        if self.model.is_some_and(|current| current.name != model.name) {
            return false;
        }
        self.set_shape(model.headphones);
        self.model = Some(model);
        self.details.alias = read(0).map(str::to_owned);
        self.details.serials = [3, 8, 9].map(|i| read(i).map(str::to_owned));
        self.firmware = read(4).map(str::to_owned);
        true
    }

    pub fn rename(&self, name: &str) -> Option<Vec<u8>> {
        let name = name.trim();
        if self.model.is_none() || name.is_empty() || name.chars().any(char::is_control) {
            return None;
        }
        let mut frame = vec![4, 0, 4, 0, 0x1a, 0, 1, u8::try_from(name.len()).ok()?, 0];
        frame.extend_from_slice(name.as_bytes());
        Some(frame)
    }
    pub(crate) fn supports_cycle(&self, mask: u8) -> bool {
        let supported = if self.supports("level") { 0xf } else { 0x7 };
        let off = !self.supports("allowOff")
            || (self.settings.get("allowOff") == Some(&1) && self.sent.get("allowOff") != Some(&0));
        mask & !supported == 0 && (mask & 1 == 0 || off)
    }

    pub fn available_modes(&self) -> Vec<u8> {
        if !self.supports("mode") {
            return Vec::new();
        }
        let single = !self.headphones && self.worn == Some(1);
        let reduced = single && self.settings.get("one") != Some(&1);
        let mut modes = vec![3];
        if !reduced {
            modes.push(2);
            if self.supports("level") {
                modes.push(4);
            }
        }
        if !self.supports("allowOff") || self.settings.get("allowOff") != Some(&0) {
            modes.push(1);
        }
        modes
    }
}
