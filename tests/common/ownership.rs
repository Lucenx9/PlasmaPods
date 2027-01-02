use super::{Player, Sink, owner_of, routed_owner, single_stream, skip_candidates};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn player(pid: u32, name: &str) -> Player {
    Player {
        pid,
        desktop: name.to_owned(),
    }
}

fn airpods() -> Sink {
    let output = json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1","volume":{"left":{"value":0}},"mute":false});
    Sink::select(&[output], "00:11:22:33:44:55").unwrap()
}

#[test]
fn pause_requires_one_active_stream_exclusive_to_the_airpods() {
    let sink = airpods();
    let players = BTreeMap::from([("browser".into(), player(200, "chromium"))]);
    let owner = |routes: &[Value]| {
        let (stream, _) = single_stream(&sink, routes)?;
        routed_owner(&players, routes, stream)
    };
    let stream = |sink, pid, corked| json!({"index":7,"sink":sink, "corked":corked, "properties":{"application.process.id":pid}});
    let speakers = stream(18, "200", false);
    assert_eq!(owner(&[stream(42, "346", false)]), None);
    assert_eq!(owner(&[stream(42, "200", true)]), None);
    assert_eq!(owner(std::slice::from_ref(&speakers)), None);
    for music in [
        stream(42, "200", false),
        json!({"index":8,"sink":42,"corked":false,"properties":{"application.process.binary":"chromium","application.process.id":"456"}}),
    ] {
        assert_eq!(
            owner(std::slice::from_ref(&music)).as_deref(),
            Some("browser")
        );
        assert_eq!(owner(&[music, speakers.clone()]), None);
    }
}

#[test]
fn desktop_identity_requires_a_unique_player_and_consistent_portal_id() {
    let portal = "pipewire.access.portal.app_id";
    let flatpak = json!({"application.process.id":"12",(portal):"com.spotify.Client"});
    let spotify = player(432, "com.spotify.Client");
    assert!(spotify.matches(&flatpak, true));
    assert!(!spotify.matches(&flatpak, false));
    assert!(!player(200, "chromium").matches(&flatpak, true));
    for key in ["application.id", portal] {
        let radio = player(123, "org.example.Radio");
        let props = json!({(key):"org.example.Radio.desktop"});
        assert!(radio.matches(&props, true), "{key}");
        assert!(!radio.matches(&props, false), "{key}");
    }
    let radio = player(123, "org.example.Radio.desktop");
    let mut props = json!({"application.id":"org.example.Radio","application.name":"Radio"});
    assert!(radio.matches(&props, true));
    assert!(!radio.matches(&props, false));
    props[portal] = "org.other.Radio".into();
    assert!(!radio.matches(&props, true));
}

#[test]
fn identify_spotifast_without_process_metadata() {
    let app = player(123, "spotifast");
    let props = json!({"application.name":"Spotifast", "application.icon_name":"spotifast", "node.name":"Spotifast"});
    assert!(app.matches(&props, true));
    assert!(!app.matches(&props, false));
    for key in [
        "application.name",
        "application.icon_name",
        "node.name",
        "application.process.id",
        "application.process.binary",
        "application.id",
        "pipewire.access.portal.app_id",
    ] {
        let mut conflict = props.clone();
        conflict[key] = "other".into();
        assert!(!app.matches(&conflict, true), "{key}");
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
    let sink = airpods();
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
