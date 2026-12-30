use super::{Player, Sink, owner_of, routed_owner, skip_candidates};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn player(pid: u32, name: &str) -> Player {
    Player {
        pid,
        desktop: name.to_owned(),
    }
}

#[test]
fn two_instances_need_an_unambiguous_native_pid() {
    let mut players = BTreeMap::from([
        ("first".to_owned(), player(100, "vlc")),
        ("second".to_owned(), player(200, "vlc.desktop")),
    ]);
    let mut stream =
        json!({"sink":42,"corked":false,"properties": {"application.process.binary":"vlc"}});
    assert_eq!(owner_of(&players, &stream), None);
    stream["properties"]["application.process.id"] = "100".into();
    assert_eq!(owner_of(&players, &stream).as_deref(), Some("first"));
    let mut speakers = stream.clone();
    speakers["sink"] = 19.into();
    for (pid, expected) in [("200", Some("first")), ("100", None), ("999", None)] {
        speakers["properties"]["application.process.id"] = pid.into();
        let routes = [stream.clone(), speakers.clone()];
        assert_eq!(
            routed_owner(&players, &routes, &routes[0]).as_deref(),
            expected
        );
    }
    stream["properties"]["application.process.id"] = "200".into();
    assert_eq!(owner_of(&players, &stream).as_deref(), Some("second"));
    stream["properties"]["pipewire.access.portal.app_id"] = "vlc".into();
    assert_eq!(
        owner_of(&players, &stream),
        None,
        "sandbox PID is not a host PID"
    );
    stream["properties"]["pipewire.access.portal.app_id"] = "".into();
    players.insert("third".to_owned(), player(200, "vlc"));
    assert_eq!(
        owner_of(&players, &stream),
        None,
        "PID shared across owners"
    );
}

#[test]
fn shared_binary_on_speakers_requires_an_exact_airpods_pid() {
    let players = BTreeMap::from([
        ("first".into(), player(100, "vlc")),
        ("second".into(), player(200, "")),
    ]);
    let mut routes = [
        json!({"sink":42,"corked":false,"properties":{"application.process.binary":"vlc"}}),
        json!({"sink":19,"corked":false,"properties":{"application.process.binary":"vlc","application.process.id":"200"}}),
    ];
    let output = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    let sink = Sink::select(&[output], "00:11:22:33:44:55").unwrap();
    assert_eq!(routed_owner(&players, &routes, &routes[0]), None);
    let candidates =
        |routes: &[Value]| skip_candidates(sink.active_inputs(routes).unwrap(), routes, &players);
    assert!(candidates(&routes).is_empty());
    routes[0]["properties"]["application.process.id"] = "100".into();
    assert_eq!(
        routed_owner(&players, &routes, &routes[0]).as_deref(),
        Some("first")
    );
    assert_eq!(candidates(&routes), ["first".to_owned()].into());
}

// A child can publish a player of its own instead of acting as an audio helper.
#[test]
fn prefer_the_exact_player_over_its_parent() {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    if std::env::args_os()
        .next()
        .is_some_and(|arg| arg == "child-player")
    {
        std::io::stdin().read_line(&mut String::new()).unwrap();
        return;
    }
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap()])
        .arg0("child-player")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let players = BTreeMap::from([
        ("parent".to_owned(), player(std::process::id(), "")),
        ("child".to_owned(), player(child.id(), "")),
    ]);
    let stream = json!({"properties":{"application.process.id":child.id().to_string()}});
    let owner = owner_of(&players, &stream);
    assert!(child.wait().unwrap().success());
    assert_eq!(owner.as_deref(), Some("child"));
}
