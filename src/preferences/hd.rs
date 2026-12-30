use super::{DevicePrefs, Preferences};
use crate::microphone::Mode;
use anyhow::{Result, ensure};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum OptOut {
    Microphone,
    Standby,
    DefaultInput,
    Dictation,
}

impl Preferences {
    /// Older versions could not distinguish a missing HD mode from an opt-out.
    pub fn is_new_pair(&self, device: &str) -> bool {
        if self.load_failed || self.devices.contains_key(device) {
            return false;
        }
        !self.controls.contains_key(device) && !self.profiles.contains_key(device)
    }

    /// Seed the pair in memory so later edits keep all three defaults.
    pub fn initialize_hd(&mut self, device: String) -> bool {
        if !self.is_new_pair(&device) {
            return false;
        }
        self.devices.insert(
            device,
            DevicePrefs {
                remembered_hd: Some(Mode::Plain),
                hd_default: true,
                hd_keep_on: Some(true),
                ..self.defaults
            },
        );
        true
    }

    fn record_hd_opt_out(&mut self, device: &str, choice: OptOut) {
        self.pending_hd_opt_outs
            .entry(device.to_owned())
            .or_default()
            .insert(choice);
    }

    fn hd_permission(
        &mut self,
        device: String,
        choice: OptOut,
        value: u8,
    ) -> Result<(&mut DevicePrefs, bool)> {
        ensure!(value <= 1, "Invalid value");
        if value == 0 {
            self.record_hd_opt_out(&device, choice);
        }
        Ok((
            self.devices.entry(device).or_insert(self.defaults),
            value == 1,
        ))
    }

    pub fn dictation(&mut self, device: String, value: u8) -> Result<()> {
        let (prefs, enabled) = self.hd_permission(device, OptOut::Dictation, value)?;
        prefs.hd_dictation = enabled;
        Ok(())
    }

    pub fn default_input(&mut self, device: String, value: u8) -> Result<()> {
        let (prefs, enabled) = self.hd_permission(device, OptOut::DefaultInput, value)?;
        prefs.hd_default = enabled;
        Ok(())
    }

    pub fn keep_microphone_on(&mut self, device: String, value: u8) -> Result<()> {
        let (prefs, enabled) = self.hd_permission(device, OptOut::Standby, value)?;
        prefs.hd_keep_on = Some(enabled);
        Ok(())
    }

    pub fn remember_hd(&mut self, device: String, mode: Option<Mode>) {
        if mode.is_none() {
            self.record_hd_opt_out(&device, OptOut::Microphone);
        }
        self.devices
            .entry(device)
            .or_insert(self.defaults)
            .remembered_hd = mode;
    }

    pub fn hd_opt_out_unsaved(&self, device: &str) -> bool {
        self.pending_hd_opt_outs
            .get(device)
            .is_some_and(|choices| choices.contains(&OptOut::Microphone))
    }

    // Reloading the file must preserve HD opt-outs whose save failed.
    pub(super) fn preserve_hd_opt_outs(&self, next: &mut Self) {
        for (id, opt_outs) in &self.pending_hd_opt_outs {
            // The first save for a new pair can fail. Keep the other HD defaults
            // without copying unrelated settings over a newer file.
            let device = next.devices.entry(id.clone()).or_insert_with(|| {
                let hd = self.get(Some(id));
                DevicePrefs {
                    remembered_hd: hd.remembered_hd,
                    hd_default: hd.hd_default,
                    hd_keep_on: hd.hd_keep_on,
                    ..next.defaults
                }
            });
            for choice in opt_outs {
                match choice {
                    OptOut::Microphone => device.remembered_hd = None,
                    OptOut::Standby => device.hd_keep_on = Some(false),
                    OptOut::DefaultInput => device.hd_default = false,
                    OptOut::Dictation => device.hd_dictation = false,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_hd_only_applies_to_pairs_without_saved_settings() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":false,"popup":true,"devices":{
                "legacy":{"pause":false,"popup":true},
                "off":{"pause":true,"popup":false,"remembered_hd":null},
                "saved":{"pause":true,"popup":true,"remembered_hd":"stereo","hd_keep_on":false},
                "bad":{"pause":false,"popup":false,"remembered_hd":"invalid"}
            },"controls":{"manual":{"level":0}}}"#,
        )?;
        prefs.profiles.insert("profile".into(), Default::default());
        for pair in ["legacy", "off", "saved", "bad", "manual", "profile"] {
            assert!(!prefs.initialize_hd(pair.into()), "{pair}");
        }
        assert!(prefs.initialize_hd("new".into()));
        prefs.update(Some("new".into()), "popup", 0)?;
        let saved = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
        let new = saved.get(Some("new"));
        assert_eq!(new.remembered_hd, Some(Mode::Plain));
        assert!(new.hd_default && !new.hd_dictation && !new.pause && !new.popup);
        assert_eq!(new.hd_keep_on, Some(true));
        let old = saved.get(Some("saved"));
        assert_eq!(old.remembered_hd, Some(Mode::Stereo));
        assert!(!old.hd_default);
        assert_eq!(old.hd_keep_on, Some(false));
        Ok(())
    }

    #[test]
    fn reloading_preserves_only_the_unsaved_hd_opt_outs_for_each_pair() -> Result<()> {
        let mut disk = Preferences::default();
        for id in ["one", "two"] {
            assert!(disk.initialize_hd(id.into()));
            disk.dictation(id.into(), 1)?;
        }
        let mut unsaved = disk.clone();
        unsaved.remember_hd("one".into(), None);
        unsaved.dictation("one".into(), 0)?;
        unsaved.keep_microphone_on("two".into(), 0)?;
        unsaved.default_input("two".into(), 0)?;
        // The first save failed before this pair made a standby choice.
        unsaved.remember_hd("three".into(), None);
        assert!(unsaved.hd_opt_out_unsaved("one"));
        assert!(!unsaved.hd_opt_out_unsaved("two"));

        // A later save must also keep changes made on disk since the failed writes.
        disk.update(Some("one".into()), "popup", 0)?;
        unsaved.preserve_hd_opt_outs(&mut disk);
        let saved = Preferences::parse(&serde_json::to_vec(&disk)?)?;
        let one = saved.get(Some("one"));
        assert_eq!(one.remembered_hd, None);
        assert_eq!(one.hd_keep_on, Some(true));
        assert!(one.hd_default && !one.hd_dictation && !one.popup);
        let two = saved.get(Some("two"));
        assert_eq!(two.remembered_hd, Some(Mode::Plain));
        assert_eq!(two.hd_keep_on, Some(false));
        assert!(!two.hd_default && two.hd_dictation);
        assert!(!saved.is_new_pair("three"));
        assert_eq!(saved.get(Some("three")).hd_keep_on, None);
        Ok(())
    }

    #[test]
    fn invalid_hd_mode_cannot_enable_automatic_capture() -> Result<()> {
        use serde_json::json;
        for mode in [json!({"stereo":null}), json!(1), json!(null)] {
            let data = json!({"pause":true,"popup":false,"devices":{
                "buds":{"pause":true,"popup":false,"remembered_hd":mode}
            }});
            let prefs = Preferences::parse(&serde_json::to_vec(&data)?)?;
            assert_eq!(prefs.get(Some("buds")).remembered_hd, None, "{mode}");
        }
        Ok(())
    }

    #[test]
    fn invalid_hd_choices_do_not_block_other_pairs() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"language":2,"devices":{
                "buds":{"pause":false,"popup":true,"remembered_hd":"unknown"},
                "other":{"pause":true,"popup":false,"remembered_hd":"plain","hd_default":true}
            }}"#,
        )?;
        let buds = prefs.get(Some("buds"));
        assert_eq!(buds.remembered_hd, None);
        assert!(!buds.pause);
        prefs.remember_hd("buds".into(), Some(Mode::Stereo));
        let saved = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
        assert_eq!(saved.language, 2);
        assert_eq!(saved.get(Some("buds")).remembered_hd, Some(Mode::Stereo));
        assert_eq!(saved.get(Some("other")).remembered_hd, Some(Mode::Plain));
        assert!(saved.get(Some("other")).hd_default);
        Ok(())
    }

    #[test]
    fn invalid_hd_permissions_stay_off() -> Result<()> {
        let prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"devices":{
                "buds":{"pause":true,"popup":false,"hd_default":1,
                    "hd_dictation":"true","hd_keep_on":"false"}
            }}"#,
        )?;
        let buds = prefs.get(Some("buds"));
        assert!(!buds.hd_default && !buds.hd_dictation);
        assert_eq!(buds.hd_keep_on, Some(false));
        assert_eq!(prefs.get(Some("new")).hd_keep_on, None);
        Ok(())
    }

    fn check_permission(
        key: &str,
        default: Option<bool>,
        set: impl Fn(&mut Preferences, String, u8) -> Result<()>,
    ) -> Result<()> {
        let legacy = serde_json::json!({"pause":true, "popup":false, (key):true});
        let mut prefs = Preferences::parse(&serde_json::to_vec(&legacy)?)?;
        prefs.remember_hd("two".into(), Some(Mode::Stereo));
        assert!(set(&mut prefs, "one".into(), 2).is_err());
        let expected = default.map(serde_json::Value::Bool);
        for enabled in [true, false] {
            set(&mut prefs, "one".into(), u8::from(enabled))?;
            prefs = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
            let current = serde_json::to_value(prefs.get(Some("one")))?;
            assert_eq!(current[key], enabled);
            for pair in ["two", "unknown"] {
                let other = serde_json::to_value(prefs.get(Some(pair)))?;
                assert_eq!(other.get(key), expected.as_ref(), "{pair} {key}");
            }
        }
        Ok(())
    }

    #[test]
    fn dictation_is_per_pair_and_requires_a_separate_opt_in() -> Result<()> {
        check_permission("hd_dictation", Some(false), Preferences::dictation)
    }

    #[test]
    fn default_input_is_per_pair_and_ignores_legacy_defaults() -> Result<()> {
        check_permission("hd_default", Some(false), Preferences::default_input)
    }

    #[test]
    fn standby_is_per_pair_and_ignores_legacy_defaults() -> Result<()> {
        check_permission("hd_keep_on", None, Preferences::keep_microphone_on)
    }
}
