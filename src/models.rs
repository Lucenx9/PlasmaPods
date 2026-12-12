use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Model {
    pub name: &'static str,
    pub number: &'static str,
    pub controls: &'static [&'static str],
    pub headphones: bool,
}

const BASIC: &[&str] = &["microphone"];
const STEM: &[&str] = &["microphone", "hold"];
const PRO: &[&str] = &["microphone", "hold", "one", "mode"];
const ADAPTIVE: &[&str] = &[
    "microphone",
    "hold",
    "one",
    "mode",
    "level",
    "conversation",
    "personal",
];
const PRO_ADAPTIVE: &[&str] = &[
    "microphone",
    "hold",
    "one",
    "mode",
    "level",
    "conversation",
    "personal",
    "allowOff",
];
const MAX: &[&str] = &["mode"];
const MAX_ADAPTIVE: &[&str] = &["mode", "level", "conversation", "personal"];

struct Family {
    name: &'static str,
    numbers: &'static [&'static str],
    controls: &'static [&'static str],
    headphones: bool,
}

const FAMILIES: &[Family] = &[
    Family {
        name: "AirPods 1",
        numbers: &["A1523", "A1722"],
        controls: BASIC,
        headphones: false,
    },
    Family {
        name: "AirPods 2",
        numbers: &["A2032", "A2031"],
        controls: BASIC,
        headphones: false,
    },
    Family {
        name: "AirPods 3",
        numbers: &["A2565", "A2564"],
        controls: STEM,
        headphones: false,
    },
    Family {
        name: "AirPods 4",
        numbers: &["A3053", "A3050", "A3054"],
        controls: STEM,
        headphones: false,
    },
    Family {
        name: "AirPods 4 (ANC)",
        numbers: &["A3056", "A3055", "A3057"],
        controls: ADAPTIVE,
        headphones: false,
    },
    Family {
        name: "AirPods 5",
        numbers: &["A3531", "A3532", "A3533", "A3439", "A3440", "A3441"],
        controls: ADAPTIVE,
        headphones: false,
    },
    Family {
        name: "AirPods Pro 1",
        numbers: &["A2084", "A2083"],
        controls: PRO,
        headphones: false,
    },
    Family {
        name: "AirPods Pro 2",
        numbers: &["A2931", "A2699", "A2698", "A3047", "A3048", "A3049"],
        controls: PRO_ADAPTIVE,
        headphones: false,
    },
    Family {
        name: "AirPods Pro 3",
        numbers: &["A3063", "A3064", "A3065"],
        controls: PRO_ADAPTIVE,
        headphones: false,
    },
    Family {
        name: "AirPods Max 1",
        numbers: &["A2096", "A3184"],
        controls: MAX,
        headphones: true,
    },
    Family {
        name: "AirPods Max 2",
        numbers: &["A3454"],
        controls: MAX_ADAPTIVE,
        headphones: true,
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
                headphones: family.headphones,
            })
        })
    }

    pub(crate) fn information_number(data: &[u8]) -> Option<&str> {
        // Require complete alias, model and manufacturer fields before trusting the response.
        let mut fields = data.split_inclusive(|b| *b == 0);
        let mut next = || std::str::from_utf8(fields.next()?.strip_suffix(&[0])?).ok();
        next()?;
        let number = next()?.trim();
        let manufacturer = next()?.trim();
        (!number.is_empty() && !manufacturer.is_empty()).then_some(number)
    }
}

impl crate::Device {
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
