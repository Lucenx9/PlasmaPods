use crate::preferences::Preset;
use anyhow::{Context, Result, ensure};
use plasmapods::Session;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Profile {
    pub settings: Option<Preset>,
    pub app: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Profiles([Profile; 4]);

fn slot(id: u8) -> Result<usize> {
    ensure!((1..=4).contains(&id), "Invalid value");
    Ok(usize::from(id - 1))
}

impl Profiles {
    pub fn get(&self, id: u8) -> Result<Preset> {
        self.0[slot(id)?]
            .settings
            .context("Save this profile first")
    }

    pub fn save(&mut self, id: u8, session: &Session) -> Result<()> {
        self.0[slot(id)?].settings = Some(Preset::capture(session)?);
        Ok(())
    }

    pub fn remove(&mut self, id: u8) -> Result<()> {
        self.0[slot(id)?] = Profile::default();
        Ok(())
    }

    pub fn bind(&mut self, rule: &str) -> Result<()> {
        let (id, app) = rule.split_once(':').context("Invalid value")?;
        let id = id.parse().ok().context("Invalid value")?;
        self.get(id)?;
        let app = app.trim().trim_end_matches(".desktop");
        ensure!(
            app.len() <= 128
                && app
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c)),
            "Invalid application ID"
        );
        let index = slot(id)?;
        ensure!(
            !self
                .0
                .iter()
                .enumerate()
                .any(|(i, p)| i != index && p.app.as_deref() == Some(app)),
            "Application already assigned"
        );
        self.0[index].app = (!app.is_empty()).then(|| app.to_owned());
        Ok(())
    }

    pub fn automated(&self) -> bool {
        self.0.iter().any(|p| p.app.is_some())
    }

    pub fn for_app(&self, app: &str) -> Option<Preset> {
        self.0
            .iter()
            .find(|p| p.app.as_deref() == Some(app))?
            .settings
    }
}

// Observe changes outside the AACP loop. Never reassert a rule on every volume update.
pub fn applications(address: bluer::Address) -> impl futures_util::Stream<Item = Option<String>> {
    use futures_util::StreamExt;
    futures_util::stream::unfold(address, |address| async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        Some((plasmapods::audio::active_app(address).await, address))
    })
    .filter_map(|result| std::future::ready(result.ok()))
}
