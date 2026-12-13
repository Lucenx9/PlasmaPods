use super::*;
use std::collections::HashMap;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};
use zbus::{Connection, connection::Builder};

async fn private_bus() -> (tokio::process::Child, Connection) {
    let mut daemon = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .env("XDG_DATA_DIRS", "/nonexistent")
        .env("XDG_DATA_HOME", "/nonexistent")
        .kill_on_drop(true)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(daemon.stdout.take().unwrap())
        .read_line(&mut line)
        .await
        .unwrap();
    let bus = Builder::address(line.trim()).build().await.unwrap();
    (daemon, bus)
}

type Entry = (String, String);
type Entries = HashMap<Entry, Vec<u8>>;
type Notification = (String, String);
type NoticeArgs = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, zbus::OwnedVariant>,
    i32,
);

struct Desktop {
    notices: mpsc::UnboundedSender<Notification>,
    entries: Entries,
}

async fn desktop(bus: &Connection) -> mpsc::UnboundedReceiver<Notification> {
    use futures_util::StreamExt;
    let (notices, rx) = mpsc::unbounded_channel();
    let mut desktop = Desktop {
        notices,
        entries: Entries::new(),
    };
    let mut messages = zbus::MessageStream::from(bus);
    bus.request_name("org.kde.kwalletd6").await.unwrap();
    bus.request_name("org.freedesktop.Notifications")
        .await
        .unwrap();
    let bus = bus.clone();
    tokio::spawn(async move {
        while let Some(Ok(message)) = messages.next().await {
            if message.message_type() == zbus::message::Type::MethodCall {
                desktop.respond(&bus, &message).await.unwrap();
            }
        }
    });
    rx
}

impl Desktop {
    async fn respond(&mut self, bus: &Connection, msg: &zbus::Message) -> zbus::Result<()> {
        let header = msg.header();
        let body = msg.body();
        match header.member().unwrap().as_str() {
            "Notify" => {
                let (_, _, _, title, body, ..) = body.deserialize::<NoticeArgs>()?;
                self.notices.send((title, body)).unwrap();
                bus.reply(&header, &1u32).await
            }
            "localWallet" => bus.reply(&header, &"test").await,
            "open" => bus.reply(&header, &4i32).await,
            "close" => bus.reply(&header, &0i32).await,
            "hasFolder" => bus.reply(&header, &true).await,
            "writeEntry" => {
                let (_, folder, id, value, _) =
                    body.deserialize::<(i32, String, String, Vec<u8>, String)>()?;
                self.entries.insert((folder, id), value);
                bus.reply(&header, &0i32).await
            }
            _ => self.query(bus, msg).await,
        }
    }

    async fn query(&mut self, bus: &Connection, msg: &zbus::Message) -> zbus::Result<()> {
        let header = msg.header();
        let (_, folder, id, _) = msg.body().deserialize::<(i32, String, String, String)>()?;
        let key = (folder, id);
        match header.member().unwrap().as_str() {
            "hasEntry" => bus.reply(&header, &self.entries.contains_key(&key)).await,
            "readEntry" => {
                bus.reply(
                    &header,
                    &self.entries.get(&key).cloned().unwrap_or_default(),
                )
                .await
            }
            "removeEntry" => {
                self.entries.remove(&key);
                bus.reply(&header, &0i32).await
            }
            _ => panic!("Unexpected KWallet operation"),
        }
    }
}

#[tokio::test]
async fn wallet_preserves_keys_across_sessions_and_removes_only_the_selected_pair() {
    use wallet::{Operation::*, access};
    let (_daemon, bus) = private_bus().await;

    let _notices = desktop(&bus).await;
    let first = bluer::Address([1; 6]);
    let second = bluer::Address([2; 6]);
    let keys = wire::Keys::from_response(&wire::tests::response()).unwrap();
    for addr in [first, second] {
        assert!(access(&bus, addr, Load).await.unwrap().is_none());
        access(&bus, addr, Save(&keys)).await.unwrap();
    }
    access(&bus, first, Delete).await.unwrap();
    assert!(access(&bus, first, Load).await.unwrap().is_none());
    assert!(access(&bus, second, Load).await.unwrap().as_ref() == Some(&keys));
}
#[tokio::test]
async fn nearby_notice_omits_unknown_components_and_repeats_cannot_trigger_reconnect() {
    let (_daemon, bus) = private_bus().await;
    let mut rx = desktop(&bus).await;
    let mut history = notice::History::default();
    let reading = wire::Reading {
        levels: [Some((47, false)), Some((90, true)), None],
        free: true,
        lid_open: true,
    };
    let address = bluer::Address([0x51, 0x52, 0x53, 0x6b, 0xec, 0x81]);
    let popup = notice::Popup {
        bus: &bus,
        language: 2,
        name: "<AirPods>",
        auto_connect: true,
    };
    let pair = Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap());
    let mut active = Settings::default();
    active.targets.insert(
        address,
        Target {
            pair,
            enrollment: 1,
            auto_connect: false,
            lid_popup: false,
        },
    );
    let mut offline = active.clone();
    let target = offline.targets.get_mut(&address).unwrap();
    target.pair.connected = false;
    target.auto_connect = true;
    let mut recent = BTreeMap::new();
    active.transition(offline, &mut recent);
    let interrupted = recent.entry(address).or_default();
    assert!(!interrupted.nearby(&popup, address, &reading).await);
    assert!(
        !interrupted
            .nearby(&popup, bluer::Address([2; 6]), &reading)
            .await
    );
    assert!(rx.try_recv().is_err());
    assert!(history.nearby(&popup, address, &reading).await);
    let (title, body) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(title.contains("vicinanze"));
    assert!(body.contains("47%") && body.contains("90%"));
    assert!(!body.contains("Custodia") && !body.contains("<AirPods>"));
    assert!(!history.nearby(&popup, address, &reading).await);
    assert!(
        !history
            .nearby(&popup, bluer::Address([2; 6]), &reading)
            .await
    );
    assert!(rx.try_recv().is_err());
}
#[tokio::test]
async fn disabling_proximity_forgets_material_and_late_responses_cannot_reenroll() {
    let (_daemon, bus) = private_bus().await;
    let mut rx = desktop(&bus).await;
    let addr = bluer::Address([1; 6]);
    let frame = wire::tests::response();
    let keys = wire::Keys::from_response(&frame).unwrap();
    wallet::access(&bus, addr, wallet::Operation::Save(&keys))
        .await
        .unwrap();
    let mut service = Service::new(&bus);
    service.forget(addr, 1);
    service.receive(addr, &frame);
    let (_, msg) = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(msg.contains("removed"));
    assert!(
        wallet::access(&bus, addr, wallet::Operation::Load)
            .await
            .unwrap()
            .is_none()
    );
}
#[tokio::test]
async fn monitor_restarts_on_wake_only() {
    let (_daemon, bus) = private_bus().await;
    bus.request_name("org.freedesktop.login1").await.unwrap();
    let mut resumed = std::pin::pin!(monitor::resume(&bus));
    for sleeping in [true, false] {
        let signal = async {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                bus.emit_signal(
                    None::<&str>,
                    "/org/freedesktop/login1",
                    "org.freedesktop.login1.Manager",
                    "PrepareForSleep",
                    &(sleeping,),
                )
                .await
                .unwrap();
            }
        };
        tokio::select! {
            result=&mut resumed=>{result.unwrap(); assert!(!sleeping);return}
            _=signal=>unreachable!(),
            _=tokio::time::sleep(std::time::Duration::from_millis(if sleeping{80}else{2000}))=>assert!(sleeping),
        }
    }
}

#[tokio::test]
async fn wake_rechecks_readings_even_when_the_only_pair_is_connected() {
    let (_daemon, bus) = private_bus().await;
    let mut settings = Settings::default();
    settings.targets.insert(
        Address([1; 6]),
        Target {
            pair: Pair::simulated(0, plasmapods::Model::lookup("A3048").unwrap()),
            enrollment: 1,
            auto_connect: false,
            lid_popup: false,
        },
    );
    let (_settings, current) = watch::channel(settings.clone());
    let (sender, changed) = watch::channel(Snapshots::new());
    let worker = Worker {
        bus,
        publisher: readings::Publisher { current, sender },
        loaded: BTreeMap::new(),
        waiting: HashSet::new(),
    };
    let mut scan = monitor::ScanState::default();
    let task = worker.monitor(&settings, &mut scan, std::future::ready(()));
    tokio::time::timeout(std::time::Duration::from_millis(250), task)
        .await
        .expect("resume ignored while scan is idle");
    assert!(changed.has_changed().unwrap());
}
