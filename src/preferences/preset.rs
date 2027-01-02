use super::validated_controls;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

/// Only the listening settings explicitly confirmed by a device are saved.
#[derive(Clone, Copy, PartialEq, Serialize)]
pub struct Preset {
    pub mode: u8,
    level: Option<u8>,
    conversation: Option<u8>,
}

impl Preset {
    // Pins and profiles require a valid mode. All other settings are optional.
    pub(crate) fn saved<'de, D: serde::Deserializer<'de>>(
        input: D,
    ) -> Result<Option<Self>, D::Error> {
        let serde_json::Value::Object(raw) = serde_json::Value::deserialize(input)? else {
            return Ok(None);
        };
        let mut settings = validated_controls(raw);
        Ok(settings.remove("mode").map(|mode| Self {
            mode,
            level: settings.remove("level"),
            conversation: settings.remove("conversation"),
        }))
    }

    fn entries(self) -> [(&'static str, Option<u8>); 3] {
        [
            ("conversation", self.conversation),
            ("level", self.level),
            ("mode", Some(self.mode)),
        ]
    }

    pub fn controls(self) -> impl Iterator<Item = (String, u8)> {
        self.entries()
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_owned(), value?)))
    }

    pub fn covers(self, key: &str) -> bool {
        self.entries()
            .iter()
            .any(|(name, value)| *name == key && value.is_some())
    }

    pub fn capture(session: &plasmapods::Session) -> Result<Self> {
        let device = &session.device;
        let confirmed = |key| {
            if !device.supports(key) || device.pending_edits.control(key).is_some() {
                return None;
            }
            device.settings.get(key).copied()
        };
        session.ensure_mode_idle()?;
        ensure!(
            !device.pending_edits.is_unconfirmed("mode"),
            "Listening mode unavailable"
        );
        Ok(Self {
            mode: confirmed("mode").context("Listening mode unavailable")?,
            level: confirmed("level"),
            conversation: confirmed("conversation"),
        })
    }

    pub fn filter_optional_controls(self, keep: impl Fn(&str) -> bool) -> Self {
        Self {
            mode: self.mode,
            conversation: self.conversation.filter(|_| keep("conversation")),
            level: self.level.filter(|_| keep("level")),
        }
    }

    pub fn profile_changes(self, device: &plasmapods::Device) -> Vec<(&'static str, u8)> {
        self.entries()
            .into_iter()
            .filter_map(|(key, desired)| {
                let value = desired?;
                let reading = device.settings.get(key).copied();
                let edit = device.pending_edits.control(key);
                let needed = if key == "mode" {
                    // A matching mode supersedes an expired choice without a write.
                    reading? != value || device.pending_edits.is_unconfirmed(key)
                } else {
                    // An opposite write can still land after a matching Reading.
                    reading? != value || edit.is_some_and(|choice| choice != value)
                };
                (needed && device.command(key, value).is_some()).then_some((key, value))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Controls, Preferences};

    #[test]
    fn invalid_pinned_values_do_not_hide_saved_choices() {
        for (level, mode) in [(101, 9), (-1, 256)] {
            let data = serde_json::json!({
                "pause": true, "popup": false,
                "devices": {
                    "buds": {"pause": true, "popup": false,
                        "preset": {"mode": 4, "level": level, "conversation": 1, "personal": 1, "future": true}},
                    "other": {"pause": true, "popup": false, "preset": {"mode": mode}}
                },
                "controls": {"buds": {"level": 0, "conversation": 0, "personal": 0}, "other": {"mode": 3}}
            });
            let prefs = Preferences::parse(&serde_json::to_vec(&data).unwrap()).unwrap();
            assert_eq!(
                prefs.controls(Some("buds")),
                Controls::from([("level".into(), 0)])
            );
            assert!(prefs.get(Some("other")).preset.is_none());
            assert_eq!(prefs.controls(Some("other"))["mode"], 3);
        }
    }

    #[test]
    fn malformed_pin_can_be_replaced_without_losing_other_choices() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"language":2,
                "devices":{
                    "buds":{"pause":false,"popup":true,"preset":[{"mode":4}]},
                    "other":{"pause":true,"popup":false,"preset":{"mode":2,"level":0}}
                },
                "controls":{"buds":{"level":0}}
            }"#,
        )?;
        assert!(prefs.get(Some("buds")).preset.is_none());
        assert_eq!(prefs.controls(Some("buds"))["level"], 0);
        prefs.set_preset("buds".into(), Some(Preset::capture(&listening_session())?));
        let saved = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
        assert_eq!(saved.language, 2);
        assert!(!saved.get(Some("buds")).pause);
        assert_eq!(saved.get(Some("buds")).preset.unwrap().mode, 3);
        assert_eq!(saved.get(Some("other")).preset.unwrap().level, Some(0));
        Ok(())
    }

    #[test]
    fn malformed_profiles_release_only_their_own_apps() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"profiles":{"buds":[
                {"settings":false,"app":"music"},
                {"settings":{"mode":4,"level":0},"app":"work"},
                [{"mode":2},"player"],null
            ]}}"#,
        )?;
        let profiles = prefs.profiles.get_mut("buds").unwrap();
        for slot in [1, 3, 4] {
            assert!(
                profiles.get(slot).is_err(),
                "unexpected profile in slot {slot}"
            );
        }
        profiles.save(1, &listening_session())?;
        let saved = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
        let profiles = &saved.profiles["buds"];
        assert_eq!(profiles.get(1)?.mode, 3);
        assert!(profiles.for_app("music").is_none());
        assert_eq!(profiles.for_app("work").unwrap().level, Some(0));
        Ok(())
    }

    #[test]
    fn malformed_saved_apps_leave_the_profiles_and_other_pairs_usable() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"language":2,"profiles":{
                "buds":[{"settings":{"mode":3,"level":0},"app":false},
                        {"settings":{"mode":2},"app":[]},
                        {"settings":{"mode":1},"app":{}},
                        {"settings":{"mode":4},"app":7}],
                "other":[{"settings":{"mode":2},"app":"player"},{},{},{}]
            }}"#,
        )?;
        let profiles = prefs.profiles.get_mut("buds").unwrap();
        assert!(!profiles.automated());
        profiles.bind("1:music")?;
        let saved = Preferences::parse(&serde_json::to_vec(&prefs)?)?;
        assert_eq!(saved.language, 2);
        assert_eq!(
            saved.profiles["buds"].for_app("music").unwrap().level,
            Some(0)
        );
        assert_eq!(saved.profiles["other"].for_app("player").unwrap().mode, 2);
        Ok(())
    }

    #[test]
    fn conflicting_saved_rules_wait_for_a_single_assignment() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"profiles":{"buds":[
                {"settings":{"mode":2},"app":"music"},
                {"settings":{"mode":3},"app":"music"},
                {"settings":{"mode":4,"level":0},"app":"work"},{}
            ]}}"#,
        )?;
        let profiles = prefs.profiles.get_mut("buds").unwrap();
        assert!(profiles.for_app("music").is_none());
        assert_eq!(profiles.get(1)?.mode, 2);
        assert_eq!(profiles.for_app("work").unwrap().level, Some(0));
        profiles.bind("3:")?;
        assert!(!profiles.automated());
        profiles.bind("1:")?;
        assert!(profiles.automated());
        assert_eq!(profiles.for_app("music").unwrap().mode, 3);
        Ok(())
    }

    #[test]
    fn invalid_saved_app_ids_do_not_block_removing_a_valid_rule() -> Result<()> {
        let mut prefs = Preferences::parse(
            br#"{"pause":true,"popup":false,"profiles":{"buds":[
                {"settings":{"mode":3},"app":""},
                {"settings":{"mode":4},"app":"player"},
                {"settings":{"mode":1},"app":" player.desktop "},
                {"settings":{"mode":2},"app":"invalid id"}
            ]}}"#,
        )?;
        let profiles = prefs.profiles.get_mut("buds").unwrap();
        profiles.bind("2:")?;
        assert!(!profiles.automated());
        Ok(())
    }

    #[test]
    fn invalid_listening_profiles_release_their_apps() {
        let data = br#"{"pause":true,"popup":false,"profiles":{"buds":[
            {"settings":{"mode":-1},"app":"music"},
            {"settings":{"mode":9},"app":"work"},
            {"settings":null,"app":"game"},
            {"settings":{"mode":4,"level":0,"conversation":3}}
        ]}}"#;
        let mut prefs = Preferences::parse(data).unwrap();
        let profiles = prefs.profiles.get_mut("buds").unwrap();
        assert!(!profiles.automated());
        for id in 1..=3 {
            assert!(profiles.get(id).is_err());
        }
        for app in ["music", "work", "game"] {
            profiles.bind(&format!("4:{app}")).unwrap();
            let saved = profiles.for_app(app).unwrap();
            assert_eq!(saved.level, Some(0));
            assert_eq!(saved.conversation, None);
        }
    }

    #[test]
    fn a_preset_keeps_only_confirmed_values() {
        let mut session = plasmapods::Session::new("ready", false);
        session.device.model = plasmapods::Model::lookup("A3048");
        session
            .device
            .settings
            .extend([("mode", 3), ("level", 0), ("conversation", 1)]);
        session.device.mark_sent("conversation", 0);
        let preset = Preset::capture(&session).unwrap();
        assert_eq!((preset.level, preset.conversation), (Some(0), None));
        let device = &mut session.device;
        device.settings.clear();
        device.pending_edits = Default::default();
        device.settings.insert("mode", 3);
        assert!(preset.profile_changes(device).is_empty());
    }

    fn listening_session() -> plasmapods::Session {
        let mut session = plasmapods::Session::new("ready", false);
        session.device.model = plasmapods::Model::lookup("A3048");
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x0d, 3, 0, 0, 0])
            .unwrap();
        session
    }

    const ON: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x28, 1, 0, 0, 0];
    const OFF: [u8; 11] = [4, 0, 4, 0, 9, 0, 0x28, 2, 0, 0, 0];
    const VOLUME: plasmapods::audio::ConversationPolicy = plasmapods::audio::ConversationPolicy {
        mode: 0,
        volume: 25,
        resume: false,
    };
    const SPEECH: [u8; 10] = [4, 0, 4, 0, 0x4b, 0, 1, 1, 0, 1];

    #[test]
    fn late_on_after_expiry_cannot_resume_speech_or_enter_a_preset() {
        let mut session = listening_session();
        session.sent("conversation", 1);
        session.sent("conversation", 0);
        session.expire_edits(session.edit_deadline().unwrap());
        session.report(&ON).unwrap();
        assert!(VOLUME.speech(&session.device, &SPEECH).is_none());
        assert_eq!(Preset::capture(&session).unwrap().conversation, None);
        let snapshot = serde_json::to_value(&session).unwrap();
        assert_eq!(snapshot["device"]["sent"]["conversation"], 0);
        assert_eq!(
            snapshot["device"]["pendingEdits"]["conversation"]["state"],
            "unconfirmed"
        );
        session.report(&OFF).unwrap();
        assert_eq!(Preset::capture(&session).unwrap().conversation, Some(0));
    }

    #[test]
    fn earlier_off_blocks_speech_and_capture_until_on_is_confirmed() {
        let mut session = listening_session();
        session.sent("conversation", 0);
        session.sent("conversation", 1);
        assert!(VOLUME.speech(&session.device, &SPEECH).is_none());
        session.report(&OFF).unwrap();
        assert!(VOLUME.speech(&session.device, &SPEECH).is_none());
        assert_eq!(Preset::capture(&session).unwrap().conversation, None);
        session.report(&ON).unwrap();
        assert_eq!(VOLUME.speech(&session.device, &SPEECH).unwrap().limit, 25);
        assert_eq!(Preset::capture(&session).unwrap().conversation, Some(1));
    }

    #[test]
    fn only_profile_apply_reverses_pending_zero_after_an_earlier_reading() {
        let mut session = listening_session();
        let reading = [4, 0, 4, 0, 9, 0, 0x2e, 49, 0, 0, 0];
        session.report(&reading).unwrap();
        let pinned = Preset::capture(&session).unwrap();
        session.sent("level", 49);
        session.sent("level", 0);
        session.report(&reading).unwrap();
        assert_eq!(Preset::capture(&session).unwrap().level, None);
        for level in [49, 80] {
            let preset = Preset {
                level: Some(level),
                ..pinned
            };
            assert_eq!(preset.profile_changes(&session.device), [("level", level)]);
        }
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x2e, 0, 0, 0, 0])
            .unwrap();
        assert_eq!(Preset::capture(&session).unwrap().level, Some(0));
    }

    #[test]
    fn preset_reverses_an_opposite_pending_command_only_on_apply() {
        let mut session = listening_session();
        session
            .device
            .settings
            .extend([("level", 49), ("conversation", 1)]);
        let preset = Preset::capture(&session).unwrap();
        let device = &mut session.device;
        assert!(preset.profile_changes(device).is_empty());
        device.mark_sent("level", 0);
        device.mark_sent("conversation", 0);
        for level in [49, 80] {
            let preset = Preset {
                level: Some(level),
                ..preset
            };
            assert_eq!(
                preset.profile_changes(device),
                [("conversation", 1), ("level", level)]
            );
        }
    }

    #[test]
    fn unconfirmed_mode_cannot_be_captured_from_stale_reading() {
        let mut session = listening_session();
        session.sent("mode", 2);
        assert_eq!(
            Preset::capture(&session).err().unwrap().to_string(),
            "Listening mode change in progress"
        );
        session.expire_edits(session.edit_deadline().unwrap());
        assert_eq!(
            Preset::capture(&session).err().unwrap().to_string(),
            "Listening mode unavailable"
        );
        session
            .report(&[4, 0, 4, 0, 9, 0, 0x0d, 2, 0, 0, 0])
            .unwrap();
        assert_eq!(Preset::capture(&session).unwrap().mode, 2);

        session.sent("mode", 3);
        session.expire_edits(session.edit_deadline().unwrap());
        assert_eq!(
            Preset::capture(&session).err().unwrap().to_string(),
            "Listening mode unavailable"
        );
        session.keep_mode();
        assert_eq!(Preset::capture(&session).unwrap().mode, 2);
    }
}
