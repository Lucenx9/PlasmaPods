use anyhow::{Context, Result, ensure};
use serde_json::json;
use std::{collections::HashMap, env, path::Path};
use tokio::{
    process::Command,
    time::{Duration, timeout},
};

const SERVICE: &str = "plasmapods-update.service";
const TIMER: &str = "plasmapods-update.timer";

fn installation(demo: bool) -> &'static str {
    if demo {
        return "demo";
    }
    let Ok(exe) = env::current_exe() else {
        return "unknown";
    };
    if exe == Path::new("/usr/bin/plasmapods") {
        return "system";
    }
    if exe.with_file_name("plasmapods-update").is_file() {
        return "user";
    }
    "source"
}

async fn systemctl(args: &[&str]) -> Result<String> {
    let output = timeout(
        Duration::from_secs(5),
        Command::new("systemctl")
            .arg("--user")
            .args(args)
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    ensure!(output.status.success(), "User service unavailable");
    Ok(String::from_utf8(output.stdout)?)
}

pub struct Updates {
    pub demo: bool,
}

#[zbus::interface(name = "io.github.Lucenx9.PlasmaPods.Updates")]
impl Updates {
    async fn check_updates(&self) -> zbus::fdo::Result<()> {
        if installation(self.demo) != "user" {
            return Err(zbus::fdo::Error::NotSupported("No per-user updater".into()));
        }
        systemctl(&["start", "--no-block", SERVICE])
            .await
            .map(|_| ())
            .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))
    }

    async fn update_status(&self) -> String {
        let method = installation(self.demo);
        let mut info = json!({"version": env!("CARGO_PKG_VERSION"), "method": method});
        if method == "user" {
            info["update"] = user_status().await.unwrap_or_default();
        }
        info.to_string()
    }
}

async fn user_status() -> Result<serde_json::Value> {
    let output = systemctl(&[
        "show",
        "--property=LoadState,ActiveState,StatusText,ExecMainExitTimestamp",
        SERVICE,
        TIMER,
    ])
    .await?;
    parse_status(&output)
}

fn parse_status(output: &str) -> Result<serde_json::Value> {
    let (service, timer) = output.split_once("\n\n").context("Missing timer")?;
    let fields: HashMap<_, _> = service
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    ensure!(
        fields.get("LoadState") == Some(&"loaded"),
        "Missing service"
    );
    let status = match fields.get("ActiveState").copied() {
        Some("failed") => "failed",
        Some("inactive") => fields
            .get("StatusText")
            .copied()
            .filter(|text| matches!(*text, "current" | "updated" | "paused"))
            .unwrap_or("idle"),
        _ if fields.get("StatusText") == Some(&"retry") => "retry",
        _ => "checking",
    };
    Ok(json!({
        "status": status,
        "automatic": timer.lines().any(|line| line == "ActiveState=active"),
        "last": fields.get("ExecMainExitTimestamp"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_only_confirmed_results() {
        for (active, message, expected) in [
            ("inactive", "", "idle"),
            ("inactive", "checking", "idle"),
            ("inactive", "current", "current"),
            ("inactive", "updated", "updated"),
            ("inactive", "paused", "paused"),
            ("activating", "current", "checking"),
            ("activating", "retry", "retry"),
            ("failed", "current", "failed"),
        ] {
            let output = format!(
                "StatusText={message}\nLoadState=loaded\nActiveState={active}\n\nActiveState=active\n"
            );
            let update = parse_status(&output).unwrap();
            assert_eq!(update["status"], expected);
            assert_eq!(update["automatic"], true);
        }
        assert!(parse_status("LoadState=not-found\n\nActiveState=inactive").is_err());
    }
}
