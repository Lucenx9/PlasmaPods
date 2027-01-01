use super::*;
use std::{path::PathBuf, process::Stdio};
use tokio::process::{Child, Command};

struct Login;
#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Login {
    #[zbus(property)]
    fn preparing_for_sleep(&self) -> bool {
        false
    }
}

// This test replaces PATH, so find the lab's tools by their location.
fn tool(name: &str) -> Command {
    let lab = PathBuf::from(std::env::var_os("PLASMAPODS_MIC_LAB").unwrap());
    let mut command = Command::new(lab.join("tools").join(name));
    command.stderr(Stdio::null()).kill_on_drop(true);
    command
}

async fn record() -> Result<Child> {
    let reader = tool("pw-record")
        .args(["--raw", "--target=0", "-P"])
        .arg("{ node.name = Reader adapter.auto-port-config = { mode = dsp monitor = false position = preserve } }")
        .arg("-")
        .stdout(Stdio::null())
        .spawn()?;
    let link = async {
        let ports = ["PlasmaPods_HD:capture_MONO", "Reader:input_FL"];
        while !tool("pw-link").args(ports).status().await?.success() {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        anyhow::Ok(())
    };
    timeout(LIMIT, link).await??;
    Ok(reader)
}

#[tokio::test]
#[ignore = "requires scripts/mic-lab's isolated PipeWire"]
async fn a_mute_made_in_the_mixer_is_published() -> Result<()> {
    let saved = |prefs: &mut Preferences| {
        prefs.remember_hd(ADDRESS.into(), Some(crate::microphone::Mode::Plain));
    };
    run(saved, async |desktop| {
        let server = desktop.bluez.object_server();
        server.at("/org/freedesktop/login1", Login).await?;
        desktop.bluez.request_name("org.freedesktop.login1").await?;
        let airpods = desktop.airpods().await?;
        airpods.report(&[4, 0, 4, 0, 6, 0, 0, 0]).await?;
        airpods.report(&identity()).await?;
        desktop.shows("/hdMic", json!("ready")).await?;
        // An unmute in the input's first two seconds is refused. Wait before recording,
        // because without audio the worker gives up after 2.5 seconds.
        tokio::time::sleep(Duration::from_millis(2100)).await;
        let _reader = record().await?;
        desktop.shows("/hdMicMuted", json!(false)).await?;
        // Without audio, the next attempt to record would also publish it, seconds later.
        for muted in [true, false] {
            let props = format!("{{ mute = {muted} }}");
            let set = ["set-param", "PlasmaPods_HD", "Props", &props];
            assert!(
                tool("pw-cli")
                    .args(set)
                    .stdout(Stdio::null())
                    .status()
                    .await?
                    .success()
            );
            let shown = desktop.shows("/hdMicMuted", json!(muted));
            timeout(Duration::from_millis(800), shown).await??;
        }
        Ok(())
    })
    .await
}
