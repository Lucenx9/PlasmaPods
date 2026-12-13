use super::{Player, owner_of};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn two_instances_need_an_unambiguous_native_pid() {
    let player = |pid, name: &str| Player {
        pid,
        desktop: name.to_owned(),
    };
    let mut players = BTreeMap::from([
        ("first".to_owned(), player(100, "vlc")),
        ("second".to_owned(), player(200, "vlc.desktop")),
    ]);
    let mut stream = json!({"properties": {"application.process.binary":"vlc"}});
    assert_eq!(owner_of(&players, &stream), None);
    stream["properties"]["application.process.id"] = "100".into();
    assert_eq!(owner_of(&players, &stream).as_deref(), Some("first"));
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
