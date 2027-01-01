mod hd;
mod preset;
pub(crate) use preset::Preset;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

fn config() -> Result<std::path::PathBuf> {
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|root| root.is_absolute())
        .or_else(|| {
            if cfg!(test) {
                panic!("This test would use the real settings. Set XDG_CONFIG_HOME for it.");
            }
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
        });
    Ok(root
        .context("Settings unavailable")?
        .join("plasmapods/preferences.json"))
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct DevicePrefs {
    pub pause: bool,
    pub popup: bool,
    #[serde(default)]
    pub alerts: bool,
    #[serde(default)]
    pub osd: bool,
    #[serde(default)]
    pub proximity: bool,
    #[serde(default)]
    pub auto_connect: bool,
    #[serde(default)]
    pub lid_popup: bool,
    #[serde(default)]
    pub pause_last: bool,
    #[serde(default, deserialize_with = "saved_number")]
    pub duck_mode: u8,
    #[serde(default)]
    pub duck_resume: bool,
    #[serde(default)]
    pub history: bool,
    #[serde(default)]
    pub export_battery: bool,
    #[serde(default)]
    pub resume: bool,
    #[serde(default, deserialize_with = "saved_number")]
    pub duck: u8,
    #[serde(default, deserialize_with = "Preset::saved")]
    pub preset: Option<Preset>,
    #[serde(default, deserialize_with = "saved_hd_mode")]
    pub remembered_hd: Option<crate::microphone::Mode>,
    // Missing means the first HD setup can offer standby. Older versions
    // read a missing field as off and cannot read a JSON null.
    #[serde(
        default,
        deserialize_with = "saved_standby",
        skip_serializing_if = "Option::is_none"
    )]
    pub hd_keep_on: Option<bool>,
    #[serde(default, deserialize_with = "saved_hd_permission")]
    pub hd_default: bool,
    #[serde(default, deserialize_with = "saved_hd_permission")]
    pub hd_dictation: bool,
    #[serde(default, deserialize_with = "saved_microphone_side")]
    pub microphone_side: Option<u8>,
}

impl Default for DevicePrefs {
    fn default() -> Self {
        Self {
            pause: true,
            popup: true,
            alerts: false,
            osd: false,
            proximity: false,
            auto_connect: false,
            lid_popup: false,
            pause_last: false,
            duck_mode: 0,
            duck_resume: false,
            history: false,
            export_battery: false,
            resume: true,
            duck: 0,
            preset: None,
            remembered_hd: None,
            hd_keep_on: None,
            hd_default: false,
            hd_dictation: false,
            microphone_side: None,
        }
    }
}

pub type Controls = BTreeMap<String, u8>;
type RawControls = BTreeMap<String, serde_json::Value>;

fn saved_number<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u8, D::Error> {
    let value = serde_json::Value::deserialize(input)?;
    // Let each field's validator reject MAX. Defaulting an invalid mode to zero
    // here would turn a saved percentage into a volume cap.
    Ok(u8::deserialize(value).unwrap_or(u8::MAX))
}

fn saved_hd_mode<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<crate::microphone::Mode>, D::Error> {
    // Only the strings we save can authorize capture on reconnect. Serde
    // also accepts an object such as {"stereo":null} for a unit variant.
    let value = serde_json::Value::deserialize(input)?;
    if !value.is_string() {
        return Ok(None);
    }
    Ok(crate::microphone::Mode::deserialize(value).ok())
}

fn saved_hd_permission<'de, D: serde::Deserializer<'de>>(input: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(input)?.as_bool() == Some(true))
}

fn saved_standby<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<bool>, D::Error> {
    // Only an absent field should offer standby on first setup.
    saved_hd_permission(input).map(Some)
}

fn saved_microphone_side<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<u8>, D::Error> {
    let side = serde_json::Value::deserialize(input)?.as_u64();
    Ok(side.filter(|&side| side <= 2).map(|side| side as u8))
}

fn validated_controls(raw: impl IntoIterator<Item = (String, serde_json::Value)>) -> Controls {
    let mut settings = raw
        .into_iter()
        .filter_map(|(key, value)| Some((key, u8::try_from(value.as_u64()?).ok()?)))
        .collect();
    plasmapods::Device::validate_settings(&mut settings);
    settings
}

fn saved_controls<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<String, Controls>, D::Error> {
    let pairs = BTreeMap::<String, RawControls>::deserialize(input)?;
    Ok(pairs
        .into_iter()
        .map(|(id, mut raw)| {
            raw.remove("microphone");
            (id, validated_controls(raw))
        })
        .collect())
}

fn saved_devices<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<String, DevicePrefs>, D::Error> {
    // Serde also reads a struct from an array. Require named fields so a
    // boolean's position cannot grant proximity or microphone permissions.
    #[derive(Deserialize)]
    struct Named {
        #[serde(flatten)]
        prefs: DevicePrefs,
    }

    let pairs = BTreeMap::<String, Named>::deserialize(input)?;
    Ok(pairs
        .into_iter()
        .map(|(id, pair)| (id, pair.prefs))
        .collect())
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(skip)]
    load_failed: bool,
    // Keep each revocation in memory until a successful save includes it.
    #[serde(skip)]
    pending_hd_opt_outs: BTreeMap<String, BTreeSet<hd::OptOut>>,
    #[serde(flatten)]
    pub defaults: DevicePrefs,
    #[serde(default, deserialize_with = "saved_number")]
    pub language: u8,
    #[serde(default)]
    pub indicator: bool,
    /// Offer the optional setup until it is answered. Files from before it existed never do.
    #[serde(default)]
    pub setup: bool,
    #[serde(default, deserialize_with = "saved_devices")]
    devices: BTreeMap<String, DevicePrefs>,
    #[serde(default, deserialize_with = "saved_controls")]
    controls: BTreeMap<String, Controls>,
    #[serde(default)]
    pub profiles: BTreeMap<String, crate::profiles::Profiles>,
    // Opt-out and the obligation to remove the wallet entry are saved atomically.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub pending_key_removals: BTreeSet<String>,
}

impl Preferences {
    fn parse(data: &[u8]) -> Result<Self> {
        // Early versions stored just [pause, popup].
        if let Ok([pause, popup]) = serde_json::from_slice::<[bool; 2]>(data) {
            return Ok(Self {
                defaults: DevicePrefs {
                    pause,
                    popup,
                    resume: false,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        let mut prefs: Self = serde_json::from_slice(data)?;
        // Legacy defaults apply to every pair. Sharing, proximity and writes require a device opt-in.
        prefs.defaults.proximity = false;
        for device in prefs.devices.values_mut().chain([&mut prefs.defaults]) {
            device.validate_conversation();
            device.validate_proximity();
        }
        prefs.defaults.history = false;
        // A fresh setup saves relative volume here. Only a pair can choose to pause.
        if prefs.defaults.duck_mode == 2 {
            prefs.defaults.duck_mode = 0;
            prefs.defaults.duck = 0;
        }
        prefs.defaults.duck_resume = false;
        prefs.defaults.export_battery = false;
        prefs.defaults.preset = None;
        prefs.defaults.remembered_hd = None;
        prefs.defaults.hd_keep_on = None;
        prefs.defaults.hd_default = false;
        prefs.defaults.hd_dictation = false;
        prefs.defaults.microphone_side = None;
        if prefs.language > 2 {
            prefs.language = 0
        }
        Ok(prefs)
    }

    pub fn without_pair(&self, key: &str, demo: bool) -> Result<Self> {
        // The startup fallback for unreadable settings contains no other pairs.
        let mut next = if demo {
            // The demo never saves. Its in-memory choices are already current.
            self.clone()
        } else {
            let mut saved = Self::read()?;
            self.preserve_hd_opt_outs(&mut saved);
            if saved.get(Some(key)).proximity {
                saved.pending_key_removals.insert(key.to_owned());
            }
            saved
        };
        next.devices.remove(key);
        next.controls.remove(key);
        next.profiles.remove(key);
        Ok(next)
    }

    pub fn removed_keys(&mut self, removed: &[String]) -> Result<()> {
        self.pending_key_removals
            .retain(|key| !removed.contains(key));
        // The wallet can take a minute. Preserve intervening changes on disk.
        let mut next = Self::read()?;
        let count = next.pending_key_removals.len();
        next.pending_key_removals
            .retain(|key| !removed.contains(key));
        if next.pending_key_removals.len() != count {
            self.preserve_hd_opt_outs(&mut next);
            next.save()?;
            self.pending_hd_opt_outs.clear();
        }
        Ok(())
    }

    pub fn disable_history(&mut self) {
        for prefs in self.devices.values_mut() {
            prefs.history = false;
        }
    }

    fn read() -> Result<Self> {
        match std::fs::read(config()?) {
            Ok(data) => Self::parse(&data),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self {
                setup: true,
                // Files from before these were on by default keep them off.
                defaults: DevicePrefs {
                    alerts: true,
                    osd: true,
                    duck_mode: 1,
                    duck: 60,
                    ..DevicePrefs::default()
                },
                ..Self::default()
            }),
            Err(error) => Err(error.into()),
        }
    }

    pub fn load() -> Self {
        // Unreadable settings may contain an opt-out. Only a missing file is a fresh setup.
        Self::read().unwrap_or_else(|_| Self {
            load_failed: true,
            defaults: DevicePrefs {
                pause: false,
                resume: false,
                ..DevicePrefs::default()
            },
            ..Self::default()
        })
    }

    pub fn may_need_proximity(&self, pair_count: usize) -> bool {
        self.defaults.proximity
            || !self.pending_key_removals.is_empty()
            // Fall back to the catalog lookups if there are more saved pairs to scan.
            || self.devices.len() > pair_count
            || self.devices.values().any(|prefs| prefs.proximity)
    }

    pub fn get(&self, device: Option<&str>) -> DevicePrefs {
        let mut effective = device
            .and_then(|id| self.devices.get(id))
            .copied()
            .unwrap_or(self.defaults);
        // Keep the stored resume choice while automatic pausing is off.
        effective.resume &= effective.pause;
        effective
    }
    pub fn controls(&self, device: Option<&str>) -> Controls {
        let mut choices = device
            .and_then(|id| self.controls.get(id))
            .cloned()
            .unwrap_or_default();
        if let Some(snapshot) = self.get(device).preset {
            choices.retain(|key, _| !snapshot.covers(key));
        }
        choices
    }

    pub fn remember_control(&mut self, device: String, key: &str, value: u8) {
        self.controls
            .entry(device)
            .or_default()
            .insert(key.to_owned(), value);
    }

    pub fn update(&mut self, device: Option<String>, key: &str, v: u8) -> Result<()> {
        match key {
            "language" if v <= 2 => self.language = v,
            "indicator" if v <= 1 => self.indicator = v == 1,
            "setup" if v <= 1 => self.setup = v == 1,
            "language" | "indicator" | "setup" => anyhow::bail!("Invalid value"),
            _ => {
                let id = device.context("Device unavailable")?;
                if key == "proximity" && v == 1 {
                    self.pending_key_removals.remove(&id);
                }
                let prefs = self.devices.entry(id).or_insert(self.defaults);
                prefs.update(key, v)?;
            }
        }
        Ok(())
    }

    pub fn set_microphone_side(&mut self, device: String, side: u8) {
        self.devices
            .entry(device)
            .or_insert(self.defaults)
            .microphone_side = Some(side);
    }
    pub fn set_preset(&mut self, device: String, preset: Option<Preset>) {
        self.devices.entry(device).or_insert(self.defaults).preset = preset;
    }
    pub fn ensure_loaded(&self) -> Result<()> {
        ensure!(!self.load_failed, "Cannot save fallback preferences");
        Ok(())
    }

    pub fn save(&mut self) -> Result<()> {
        use std::io::Write;
        self.ensure_loaded()?;
        let path = config()?;
        let directory = path.parent().context("Invalid path")?;
        std::fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        self.pending_hd_opt_outs.clear();
        Ok(())
    }
}

impl DevicePrefs {
    fn validate_proximity(&mut self) {
        self.auto_connect &= self.proximity;
        self.lid_popup &= self.proximity;
    }

    fn validate_conversation(&mut self) {
        // An unknown mode authorizes neither a pause nor a volume change.
        if self.duck_mode > 2 {
            self.duck_mode = 0;
            self.duck = 0;
        }
        if self.duck >= 100 {
            self.duck = 0;
        }
        self.duck_resume &= self.duck_mode == 2;
    }

    fn update(&mut self, key: &str, v: u8) -> Result<()> {
        if key == "duckMode" {
            ensure!(v < 3, "Invalid value");
            self.duck_mode = v;
            self.duck_resume &= v == 2;
            return Ok(());
        }
        if key == "duck" {
            ensure!(v < 100, "Invalid value");
            self.duck = v;
            return Ok(());
        }
        ensure!(v <= 1, "Invalid value");
        let enabled = v == 1;
        match key {
            "pause" => self.pause = enabled,
            "resume" if self.pause => self.resume = enabled,
            "proximity" => {
                self.proximity = enabled;
                self.validate_proximity();
            }
            "autoConnect" if self.proximity => self.auto_connect = enabled,
            "lidPopup" if self.proximity => self.lid_popup = enabled,
            "history" => self.history = enabled,
            "pauseLast" => self.pause_last = enabled,
            "duckResume" if self.duck_mode == 2 => self.duck_resume = enabled,
            _ => self.notification(key, enabled)?,
        }
        Ok(())
    }

    fn notification(&mut self, key: &str, enabled: bool) -> Result<()> {
        match key {
            "exportBattery" => self.export_battery = enabled,
            "osd" => self.osd = enabled,
            "alerts" => self.alerts = enabled,
            "popup" => self.popup = enabled,
            _ => anyhow::bail!("Invalid value"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_pairs_never_inherit_proximity_sharing_or_automatic_writes() {
        let data = br#"{"pause":true,"popup":false,"proximity":true,"auto_connect":true,
            "export_battery":true,"preset":{"mode":3}}"#;
        let prefs = Preferences::parse(data).unwrap();
        let other = prefs.get(Some("other"));
        assert!(!other.proximity && !other.auto_connect && !other.export_battery);
        assert!(other.preset.is_none());
        assert!(other.pause && !other.popup);
    }

    #[test]
    fn proximity_scan_falls_back_for_removals_and_larger_saved_lists() -> Result<()> {
        let mut prefs = Preferences::parse(br#"{"pause":true,"popup":false,"proximity":true}"#)?;
        assert!(!prefs.may_need_proximity(1));
        prefs.defaults.proximity = true;
        assert!(prefs.may_need_proximity(1));
        prefs.defaults.proximity = false;
        prefs.pending_key_removals.insert("forgotten".into());
        assert!(prefs.may_need_proximity(1));
        prefs.pending_key_removals.clear();

        prefs.update(Some("a".into()), "pause", 0)?;
        prefs.update(Some("b".into()), "pause", 0)?;
        assert!(prefs.may_need_proximity(1));
        assert!(!prefs.may_need_proximity(2));
        prefs.update(Some("b".into()), "proximity", 1)?;
        assert!(prefs.may_need_proximity(2));
        Ok(())
    }

    #[test]
    fn enabling_proximity_does_not_restore_stale_opt_ins() {
        let data = br#"{"pause":true,"popup":false,"devices":{
            "off":{"pause":true,"popup":false,"proximity":false,"auto_connect":true,"lid_popup":true},
            "on":{"pause":true,"popup":false,"proximity":true,"auto_connect":true,"lid_popup":true}
        }}"#;
        let mut prefs = Preferences::parse(data).unwrap();
        prefs.pending_key_removals.insert("off".into());
        prefs.update(Some("off".into()), "proximity", 0).unwrap();
        assert!(prefs.pending_key_removals.contains("off"));
        prefs.update(Some("off".into()), "proximity", 1).unwrap();
        assert!(prefs.pending_key_removals.is_empty());
        let enabled = prefs.get(Some("off"));
        assert!(enabled.proximity && !enabled.auto_connect && !enabled.lid_popup);
        let other = prefs.get(Some("on"));
        assert!(other.proximity && other.auto_connect && other.lid_popup);
    }

    #[test]
    fn invalid_saved_conversation_mode_cannot_enable_a_volume_cap() -> Result<()> {
        let prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"language":2,"devices":{
                "buds":{"pause":true,"popup":false,"duck_mode":256,"duck":25,"duck_resume":true},
                "other":{"pause":true,"popup":false,"duck_mode":1,"duck":50}
            }}"#,
        )?;
        let buds = prefs.get(Some("buds"));
        assert_eq!((buds.duck_mode, buds.duck, buds.duck_resume), (0, 0, false));
        let other = prefs.get(Some("other"));
        assert_eq!((other.duck_mode, other.duck), (1, 50));
        assert_eq!(prefs.language, 2);
        Ok(())
    }

    #[test]
    fn invalid_saved_volume_keeps_pause_and_resume() -> Result<()> {
        let prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"devices":{
                "buds":{"pause":true,"popup":true,"duck_mode":2,"duck":-1,"duck_resume":true}
            }}"#,
        )?;
        let buds = prefs.get(Some("buds"));
        assert_eq!((buds.duck_mode, buds.duck, buds.duck_resume), (2, 0, true));
        Ok(())
    }

    #[test]
    fn invalid_saved_language_can_be_replaced_without_losing_legacy_volume() -> Result<()> {
        let mut prefs =
            Preferences::parse(br#"{"pause":true,"popup":false,"language":"2","duck":25}"#)?;
        assert_eq!(prefs.language, 0);
        prefs.update(None, "language", 1)?;
        let saved = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
        assert_eq!(saved.language, 1);
        assert_eq!(saved.get(Some("buds")).duck, 25);
        Ok(())
    }

    #[test]
    fn invalid_microphone_sides_do_not_block_other_choices() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"language":2,"devices":{
                "buds":{"pause":false,"popup":false,"microphone_side":256},
                "unknown":{"pause":true,"popup":false,"microphone_side":3},
                "text":{"pause":true,"popup":false,"microphone_side":"1"},
                "other":{"pause":true,"popup":false,"microphone_side":0}
            }}"#,
        )?;
        assert_eq!(prefs.language, 2);
        assert!(!prefs.get(Some("buds")).pause);
        for pair in ["buds", "unknown", "text"] {
            assert_eq!(prefs.get(Some(pair)).microphone_side, None);
        }
        prefs.set_microphone_side("buds".into(), 2);
        let prefs = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
        assert_eq!(prefs.get(Some("buds")).microphone_side, Some(2));
        assert_eq!(prefs.get(Some("other")).microphone_side, Some(0));
        Ok(())
    }

    #[test]
    fn invalid_manual_controls_do_not_block_other_choices() -> Result<()> {
        let prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"language":2,
            "controls":{"buds":{"level":-1,"press":256,"chime":14,"microphone":1,"conversation":0},
                        "other":{"mode":3,"stem":"1"}}
        }"#,
        )?;
        assert_eq!(
            prefs.controls(Some("buds")),
            Controls::from([("conversation".into(), 0)])
        );
        assert_eq!(
            prefs.controls(Some("other")),
            Controls::from([("mode".into(), 3)])
        );
        assert_eq!(prefs.language, 2);
        Ok(())
    }

    #[test]
    fn reloading_swipe_intervals_validates_widget_choices() {
        for value in 0..=4 {
            let mut prefs = Preferences::default();
            prefs.remember_control("pair".into(), "swipeInterval", value);
            let saved = Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).unwrap();
            let controls = saved.controls(Some("pair"));
            assert_eq!(
                controls.get("swipeInterval").copied(),
                (1..=3).contains(&value).then_some(value)
            );
        }
    }

    #[test]
    fn wear_opt_outs_survive_reload_for_each_pair() {
        let mut prefs = Preferences::default();
        prefs.update(Some("first".into()), "resume", 0).unwrap();
        prefs.update(Some("second".into()), "pause", 0).unwrap();
        let saved = Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        let first = saved.get(Some("first"));
        let second = saved.get(Some("second"));
        let other = saved.get(Some("other"));
        assert!(first.pause && !first.resume);
        assert!(!second.pause && !second.resume);
        assert!(other.pause && other.resume);
    }

    #[test]
    fn notification_opt_outs_survive_reload_for_each_pair() {
        let mut prefs = Preferences::default();
        (prefs.defaults.alerts, prefs.defaults.osd) = (true, true);
        prefs.update(Some("first".into()), "alerts", 0).unwrap();
        prefs.update(Some("first".into()), "osd", 0).unwrap();
        let saved = Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        let first = saved.get(Some("first"));
        let other = saved.get(Some("other"));
        assert!(!first.alerts && !first.osd);
        assert!(other.alerts && other.osd);
    }

    #[test]
    fn unchanged_conversation_volume_survives_reload_for_each_pair() {
        let mut prefs = Preferences::default();
        (prefs.defaults.duck_mode, prefs.defaults.duck) = (1, 60);
        prefs.update(Some("first".into()), "duck", 0).unwrap();
        let saved = Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        let conversation = |pair| {
            let prefs = saved.get(Some(pair));
            (prefs.duck_mode, prefs.duck)
        };
        assert_eq!(conversation("first"), (1, 0));
        assert_eq!(conversation("other"), (1, 60));
    }

    #[test]
    fn new_pairs_never_inherit_a_pause_during_conversations() {
        let data = br#"{"pause":true,"popup":false,"duck_mode":2,"duck":25,"duck_resume":true}"#;
        let other = Preferences::parse(data).unwrap().get(Some("other"));
        assert_eq!((other.duck_mode, other.duck_resume), (0, false));
        assert_eq!(other.duck, 0);
    }

    #[test]
    fn legacy_defaults_survive_per_device_updates_and_reload() {
        for data in [
            r#"[true,false]"#,
            r#"{"pause":true,"popup":false,"language":2,"duck":25}"#,
        ] {
            let mut prefs = Preferences::parse(data.as_bytes()).unwrap();
            let language = prefs.language;
            let duck = prefs.defaults.duck;
            prefs.update(Some("first".into()), "pause", 0).unwrap();
            prefs.update(None, "indicator", 1).unwrap();
            let saved = Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).unwrap();
            assert!(!saved.get(Some("first")).pause);
            let second = saved.get(Some("second"));
            assert!(second.pause && !second.resume && !second.popup);
            assert_eq!(second.duck, duck);
            assert_eq!(saved.language, language);
            assert!(saved.indicator);
        }
    }

    #[test]
    fn invalid_global_values_are_independent_of_device_selection() {
        for (key, value) in [("language", 3), ("indicator", 2), ("setup", 2)] {
            let error = Preferences::default().update(None, key, value).unwrap_err();
            assert_eq!(error.to_string(), "Invalid value");
        }
    }
}
