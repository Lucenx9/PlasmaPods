use anyhow::{Context, Result};
use std::{env, fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
use tokio::time::{Duration, sleep, timeout};

const PACTL: &str = r#"#!/bin/sh
set -eu
if test -f burst; then printf '%s\n' "$*" >>calls; fi
# Block at a step until the test removes its hold file.
hold() {
    test -f "hold-$1" || return 0
    : >"held-$1"
    while test -f "hold-$1"; do /bin/sleep 0.01; done
}
case "$1" in
--format=json)
    test "$#" = 3 && test "$2" = list || exit 1
    if test "$3" = cards; then
        hold cards
        if test -f cards; then
            read -r cards <cards
            printf '%s\n' "$cards"
        else
            printf '[]\n'
        fi
        if test -f observed-cards; then : >rechecked-cards; fi
        : >observed-cards
        exit 0
    fi
    if test "$3" = sink-inputs; then
        read -r streams <streams
        printf '%s\n' "$streams"
        exit 0
    fi
    test "$3" = sinks || exit 1
    if test -f fail-read && ! test -f failed; then
        : >failed
        exit 1
    fi
    if test -f reads; then echo sink >>reads; fi
    hold read
    if test -f gone; then
        : >observed-missing
        printf '[]\n'
        exit 0
    fi
    index=42
    if test -f index; then read -r index <index; fi
    muted=false
    if test -f mute; then read -r muted <mute; fi
    state=RUNNING
    if test -f state; then read -r state <state; fi
    name=bluez_output.00_11_22_33_44_55.1
    if test -f name; then read -r name <name; fi
    if test -f headset; then
        read -r level <headset
        if test -f recover-stereo; then /bin/rm headset; fi
        printf '[{"index":%s,"state":"%s","name":"%s","properties":{"api.bluez5.profile":"headset-head-unit"},"channel_map":"mono","volume":{"mono":{"value":%s}},"mute":%s}]' "$index" "$state" "$name" "$level" "$muted"
        exit 0
    fi
    read -r right left <volume
    props='"bluetooth.protocol":"a2dp_sink"'
    if test -f props; then read -r props <props; fi
    printf '[{"index":%s,"state":"%s","name":"%s","properties":{%s},"channel_map":"front-right,front-left","volume":{"front-left":{"value":%s},"front-right":{"value":%s}},"mute":%s}]' "$index" "$state" "$name" "$props" "${left:-$right}" "$right" "$muted";;
subscribe)
    for flag in event gone; do
        until test -f "$flag"; do
            if test -f stop; then exit 0; fi
            /bin/sleep 0.01
        done
        if test -f burst; then exec /bin/cat burst; fi
        printf "Event 'change' on sink #42\n"
    done
    exec /bin/sleep 30;;
get-default-sink)
    hold default
    if test -f fail-default-twice; then
        if test -f first-default; then
            : >fail-read
        else
            read -r next <fail-default-twice
            echo "$next" >volume
            : >first-default
        fi
        exit 1
    fi
    if test -f fail-default && ! test -f failed-default; then
        : >failed-default
        exit 1
    fi
    read -r name <default
    printf '%s\n' "$name";;
suspend-sink)
    printf '%s %s\n' "$2" "$3" >>suspends
    hold suspend;;
set-default-sink)
    test "$2" = bluez_output.00_11_22_33_44_55.1 || exit 1
    printf '%s\n' "$2" >default;;
set-sink-mute)
    test "$2" = bluez_output.00_11_22_33_44_55.1 || exit 1
    case "$3" in
        1) echo true >mute;;
        0) echo false >mute;;
        *) exit 1;;
    esac;;
set-sink-volume)
    index=42
    if test -f index; then read -r index <index; fi
    test "$2" = "$index" || exit 1
    # WirePlumber stores a separate volume for the hands-free route.
    if test -f headset; then
        printf '%s\n' "$((${3%\%} * 65536 / 100))" >headset
        exit 0
    fi
    # Refuse this many writes. The output can be replaced after the last one.
    if test -f refuse; then
        read -r left <refuse
        if test "$left" -gt 0; then
            if test "$left" = 1 && test -f replacement; then
                read -r index <replacement
                printf '%s\n' "$index" >index
            fi
            printf '%s\n' "$((left - 1))" >refuse
            exit 1
        fi
    fi
    if test -f fail-write && ! test -f failed; then
        if test -f manual; then printf '12500\n' >volume; fi
        : >failed
        exit 1
    fi
    if test -f vanish-on-retry && test -f failed; then
        : >gone
        exit 1
    fi
    if test "$#" = 4; then
        level="$3 $4"
    elif test -f quantize; then
        level=$(( (($3 * 127 + 32768) / 65536 * 65536 + 63) / 127 ))
    else
        level=$3
    fi
    # The test may change the volume as soon as it sees this level, so write it last.
    printf '%s\n' "$level" >>written
    printf '%s\n' "$level" >volume;;
*) exit 1;;
esac
"#;

pub fn install(dir: &Path) -> Result<()> {
    let fake = dir.join("pactl");
    fs::write(&fake, PACTL)?;
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

// Run the async worker with only a fake pactl on its PATH.
pub fn isolated(exercise: impl FnOnce() -> Result<()>) -> Result<()> {
    if env::var_os("PLASMAPODS_FAKE_PULSE").is_some() {
        assert_eq!(env::var_os("PATH").unwrap(), env::current_dir()?);
        return exercise();
    }
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    install(dir)?;
    let status = Command::new(env::current_exe()?)
        .arg("--exact")
        .arg(std::thread::current().name().unwrap())
        .current_dir(dir)
        .env("PLASMAPODS_FAKE_PULSE", "1")
        .env("PATH", dir)
        .status()?;
    assert!(status.success());
    Ok(())
}

pub async fn wait_for(level: &str) -> Result<()> {
    timeout(Duration::from_secs(3), async {
        while fs::read_to_string("volume").unwrap_or_default().trim() != level {
            sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .with_context(|| format!("the volume never reached {level}"))
}

pub fn music_stream(paused: bool) -> std::io::Result<()> {
    let inputs = serde_json::json!([{"index":7,"sink":42,"corked":paused,
        "properties":{"pipewire.access.portal.app_id":"com.example.Music"}}]);
    fs::write("streams", format!("{inputs}\n"))
}
