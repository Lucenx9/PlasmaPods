use super::{AUDIO_UNAVAILABLE, pactl};
use anyhow::{Context, Result};
use bluer::Address;
use serde_json::Value;

/// A card can exist without an output, for instance with its profile set to Off.
///
/// # Errors
/// Returns an error when the server or its card list cannot be read.
pub async fn missing(address: Address) -> Result<bool> {
    absent(&list().await?, address)
}

/// Whether this pair's card plays stereo. A missing profile could be either one.
pub(super) async fn stereo(address: Address) -> Result<bool> {
    let cards = list().await?;
    let mut profiles = cards
        .iter()
        .filter(|card| matches!(bluetooth_address(card), Ok(Some(id)) if id == address))
        .map(|card| {
            card["active_profile"]
                .as_str()
                .map(|p| p.starts_with("a2dp-sink"))
        });
    let stereo = profiles.next().flatten().context(AUDIO_UNAVAILABLE)?;
    anyhow::ensure!(
        profiles.all(|value| value == Some(stereo)),
        AUDIO_UNAVAILABLE
    );
    Ok(stereo)
}

async fn list() -> Result<Vec<Value>> {
    let data = pactl(&["--format=json", "list", "cards"]).await?;
    serde_json::from_slice(&data).context(AUDIO_UNAVAILABLE)
}

fn absent(cards: &[Value], address: Address) -> Result<bool> {
    for card in cards {
        if bluetooth_address(card)? == Some(address) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn bluetooth_address(card: &Value) -> Result<Option<Address>> {
    let name = card["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("Missing card name")?;
    let props = &card["properties"];
    anyhow::ensure!(props.is_object(), "Missing card properties");
    let named = name
        .strip_prefix("bluez_card.")
        .map(|id| id.replace('_', ":").parse::<Address>())
        .transpose()?;
    // WirePlumber rules can rename a card. Native PulseAudio uses device.string,
    // which is also present on unrelated cards with values such as hw:0.
    let pipewire = match props.get("api.bluez5.address") {
        Some(id) => Some(id.as_str().context("Invalid Bluetooth address")?.parse()?),
        None => None,
    };
    let pulse = props["device.string"]
        .as_str()
        .and_then(|id| id.parse().ok());
    let mut ids = [named, pipewire, pulse].into_iter().flatten();
    let address = ids.next();
    anyhow::ensure!(
        ids.all(|id| Some(id) == address),
        "Ambiguous Bluetooth card"
    );
    if props["device.bus"] == "bluetooth" || props["device.api"] == "bluez5" {
        anyhow::ensure!(address.is_some(), "Unidentified Bluetooth card");
    }
    Ok(address)
}

#[test]
fn only_a_readable_list_without_this_pairs_card_proves_absence() -> Result<()> {
    use serde_json::json;
    let address = "AA:11:22:33:44:55".parse()?;
    let other = [
        json!({"name":"alsa_card.pci", "properties":{"device.string":"hw:0"}}),
        json!({"name":"bluez_card.AA_11_22_33_44_66", "properties":{}}),
    ];
    assert!(absent(&other, address)?);
    for card in [
        json!({"name":"bluez_card.aa_11_22_33_44_55", "properties":{}, "active_profile":"off"}),
        json!({"name":"custom", "properties":{"api.bluez5.address":"aa:11:22:33:44:55"}}),
        json!({"name":"custom", "properties":{"device.string":"AA:11:22:33:44:55"}}),
    ] {
        assert!(!absent(std::slice::from_ref(&card), address)?, "{card}");
    }
    for invalid in [
        json!({}),
        json!({"name":"custom"}),
        json!({"name":"bluez_card.broken","properties":{}}),
        json!({"name":"custom","properties":{"api.bluez5.address":42}}),
        json!({"name":"custom","properties":{"device.bus":"bluetooth"}}),
        json!({"name":"bluez_card.AA_11_22_33_44_55","properties":{"device.string":"AA:11:22:33:44:66"}}),
        json!({"name":"custom","properties":{"api.bluez5.address":"AA:11:22:33:44:66","device.string":"AA:11:22:33:44:55"}}),
    ] {
        assert!(
            absent(std::slice::from_ref(&invalid), address).is_err(),
            "{invalid}"
        );
    }
    Ok(())
}
