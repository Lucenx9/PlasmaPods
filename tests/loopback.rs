use anyhow::Result;
use plasmapods::audio::{Fade, Sink};
use serde_json::json;
use std::fs;
use tokio::time::{Duration, sleep, timeout};

#[path = "common/pulse.rs"]
#[allow(dead_code)]
mod pulse;

#[test]
fn a_loopback_output_follows_the_profile_of_its_card() -> Result<()> {
    pulse::isolated(loopback_output)
}

// WirePlumber 0.5.13 hides the device's output. The loopback in front of it keeps
// the colons in its name and has no profile.
#[tokio::main(flavor = "current_thread")]
async fn loopback_output() -> Result<()> {
    let address = "00:11:22:33:44:aa".parse()?;
    fs::write("volume", "32768\n")?;
    fs::write("name", "bluez_output.00:11:22:33:44:AA\n")?;
    fs::write("props", "\"bluez5.sink-loopback\":\"true\"\n")?;
    let card = |mac: &str, profile: &str| json!({"name":format!("bluez_card.{mac}"),"properties":{},"active_profile":profile});
    let other = card("00_11_22_33_44_BB", "a2dp-sink");
    for (profile, stereo) in [
        ("a2dp-sink", true),
        ("a2dp-sink-sbc_xq", true),
        ("headset-head-unit", false),
        ("off", false),
    ] {
        let cards = json!([other, card("00_11_22_33_44_AA", profile)]);
        fs::write("cards", format!("{cards}\n"))?;
        let sink = Sink::find(address).await?;
        assert_eq!((sink.volume, sink.stereo_a2dp), (50, stereo), "{profile}");
        // Speech lowers media, not calls.
        assert_eq!(Fade::start(&sink, 25).is_some(), stereo, "{profile}");
    }
    assert!(Sink::find("00:11:22:33:44:bb".parse()?).await.is_err());

    // A missing or ambiguous profile must be retried before lowering the volume.
    let unknown =
        json!({"name":"bluez_card.00_11_22_33_44_AA","properties":{},"active_profile":null});
    let renamed = |profile: &str| {
        json!({"name":"custom", "properties":{"api.bluez5.address":"00:11:22:33:44:AA"},
            "active_profile":profile})
    };
    let headset = renamed("headset-head-unit");
    let stereo = card("00_11_22_33_44_AA", "a2dp-sink");
    for cards in [
        json!([stereo, headset]).to_string(),
        json!([headset, stereo]).to_string(),
        json!([stereo, unknown]).to_string(),
        json!([other]).to_string(),
        json!([unknown]).to_string(),
        "[".into(),
    ] {
        fs::write("cards", format!("{cards}\n"))?;
        let error = Sink::find(address).await.unwrap_err();
        assert_eq!(error.to_string(), "Audio output unavailable", "{cards}");
    }

    let cards = json!([stereo, renamed("a2dp-sink-sbc_xq")]);
    fs::write("cards", format!("{cards}\n"))?;
    assert!(Sink::find(address).await?.stereo_a2dp);

    // A call ends between the two reads. Its volume must not pass for the stereo one.
    fs::write("volume", "19661\n")?;
    fs::write("hold-cards", "")?;
    let _ = fs::remove_file("held-cards");
    let reads = async {
        tokio::join!(Sink::find(address), async {
            while !fs::exists("held-cards")? {
                sleep(Duration::from_millis(5)).await;
            }
            let cards = json!([card("00_11_22_33_44_AA", "a2dp-sink")]);
            fs::write("cards", format!("{cards}\n"))?;
            fs::write("volume", "32768\n")?;
            fs::remove_file("hold-cards")
        })
    };
    let (sink, ended) = timeout(Duration::from_secs(5), reads).await?;
    ended?;
    let sink = sink?;
    assert_eq!((sink.volume, sink.stereo_a2dp), (50, true));
    Ok(())
}
