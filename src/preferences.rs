use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn config() -> Result<std::path::PathBuf> {
    let root = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")));
    Ok(root
        .context("Settings unavailable")?
        .join("plasmapods/preferences.json"))
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct DevicePrefs {
    pub pause: bool,
    pub popup: bool,
    #[serde(default)]
    pub resume: bool,
    #[serde(default)]
    pub duck: u8,
}

impl Default for DevicePrefs {
    fn default() -> Self {
        Self {
            pause: false,
            popup: true,
            resume: false,
            duck: 0,
        }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(flatten)]
    pub defaults: DevicePrefs,
    #[serde(default)]
    pub language: u8,
    #[serde(default)]
    pub indicator: bool,
    #[serde(default)]
    devices: BTreeMap<String, DevicePrefs>,
}

impl Preferences {
    fn parse(data: &[u8]) -> Result<Self> {
        // Early versions stored just [pause, popup].
        if let Ok([pause, popup]) = serde_json::from_slice::<[bool; 2]>(data) {
            return Ok(Self {
                defaults: DevicePrefs {
                    pause,
                    popup,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        let mut prefs: Self = serde_json::from_slice(data)?;
        if prefs.language > 2 {
            prefs.language = 0
        }
        Ok(prefs)
    }
    pub fn load() -> Result<Self> {
        Self::parse(&std::fs::read(config()?)?)
    }
    pub fn get(&self, device: Option<&str>) -> DevicePrefs {
        device
            .and_then(|id| self.devices.get(id))
            .copied()
            .unwrap_or(self.defaults)
    }
    pub fn update(&mut self, device: Option<String>, key: &str, v: u8) -> Result<()> {
        match key {
            "language" if v <= 2 => self.language = v,
            "indicator" if v <= 1 => self.indicator = v == 1,
            _ => {
                let id = device.context("Device unavailable")?;
                let prefs = self.devices.entry(id).or_insert(self.defaults);
                prefs.update(key, v)?;
            }
        }
        Ok(())
    }
    pub fn save(&self) -> Result<()> {
        use std::io::Write;
        let path = config()?;
        let directory = path.parent().context("Invalid path")?;
        std::fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
}

impl DevicePrefs {
    fn update(&mut self, key: &str, v: u8) -> Result<()> {
        match key {
            "pause" if v <= 1 => {
                self.pause = v == 1;
                self.resume &= self.pause;
            }
            "resume" if v <= 1 => {
                ensure!(self.pause, "Invalid value");
                self.resume = v == 1;
            }
            "duck" if v < 100 => self.duck = v,
            "popup" if v <= 1 => self.popup = v == 1,
            _ => anyhow::bail!("Invalid value"),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(second.pause && !second.popup);
            assert_eq!(second.duck, duck);
            assert_eq!(saved.language, language);
            assert!(saved.indicator);
        }
    }
}
