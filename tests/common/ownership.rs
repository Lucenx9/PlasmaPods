use super::{Player, owner_of, routed_owner};
use serde_json::json;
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
    assert_eq!(routed_owner(&players, &routes, &routes[0]), None);
    routes[0]["properties"]["application.process.id"] = "100".into();
    assert_eq!(
        routed_owner(&players, &routes, &routes[0]).as_deref(),
        Some("first")
    );
}
