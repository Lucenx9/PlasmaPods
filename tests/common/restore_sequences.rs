//! Random sequences of the events that decide what a reconnect restores.
//!
//! Simulated AirPods receive the real AACP writes over a local socket. The rules
//! below hold after every step, whatever the order (ADR-0003):
//!
//! 1. The session sends a saved choice on its own at most once per Bluetooth connection.
//! 2. It never does so after an explicit choice for the same setting.
//! 3. Once the AirPods are ready and the link works, no saved choice is left behind.
//!
//! A failure prints its seed and its steps. The same seed always repeats them.
use super::{
    super::{
        lifecycle::{app, ready_pair, request},
        *,
    },
    tests::isolated_bluez,
    *,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    net::Shutdown,
    os::unix::net::UnixDatagram,
};

const SEQUENCES: u64 = 500;
const STEPS: usize = 40;
const MODEL: &str = "A3063";
/// Each setting with its AACP code and the values used here.
const SETTINGS: [(&str, u8, [u8; 2]); 6] = [
    ("mode", 0x0d, [2, 3]),
    ("press", 0x17, [0, 2]),
    ("personal", 0x26, [0, 1]),
    ("conversation", 0x28, [0, 1]),
    ("level", 0x2e, [0, 80]),
    ("optimized", 0x3b, [0, 1]),
];

/// SplitMix64. Nearby seeds still give unrelated sequences.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % limit as u64) as usize
    }

    fn setting(&mut self) -> (&'static str, u8) {
        let (key, _, values) = SETTINGS[self.below(SETTINGS.len())];
        (key, values[self.below(2)])
    }
}

struct World<'a> {
    app: App<'a>,
    device: bluer::Device,
    link: Link,
    peer: UnixDatagram,
    startup: Startup,
    /// What the AirPods hold, whether or not they have reported it.
    airpods: BTreeMap<&'static str, u8>,
    /// Settings restored or chosen since the Bluetooth connection began.
    settled: BTreeSet<&'static str>,
    steps: Vec<String>,
}

impl World<'_> {
    fn check(&self, valid: bool, rule: &str) {
        assert!(valid, "{rule}\nsteps: {:#?}", self.steps);
    }

    /// Read from the preferences, because the session's own list is under test.
    fn saved(&self) -> Controls {
        self.app
            .prefs
            .controls(self.app.preference_key().as_deref())
    }

    /// A saved choice that already matches its Reading needs no write.
    fn settle_matching(&mut self, key: &'static str) {
        let device = &self.app.state.session.device;
        let Some(reading) = device.settings.get(key) else {
            return;
        };
        if device.model.is_some() && self.saved().get(key) == Some(reading) {
            self.settled.insert(key);
        }
    }

    /// Applies the writes that reached the AirPods and returns their settings.
    fn receive(&mut self) -> Vec<&'static str> {
        let mut written = Vec::new();
        let mut frame = [0; 64];
        while let Ok(size @ 1..) = self.peer.recv(&mut frame) {
            let &[4, 0, 4, 0, 9, 0, code, byte, ..] = &frame[..size] else {
                continue;
            };
            let (key, ..) = SETTINGS.iter().find(|setting| setting.1 == code).unwrap();
            let flag = matches!(*key, "personal" | "conversation" | "optimized");
            let value = if flag { 2 - byte } else { byte };
            self.steps.push(format!("  AirPods receive {key}={value}"));
            self.airpods.insert(key, value);
            written.push(*key);
        }
        written
    }

    fn receive_automatic(&mut self) {
        for key in self.receive() {
            let value = self.airpods[key];
            let saved = self.saved().get(key) == Some(&value);
            self.check(saved, "an automatic write must be the saved choice");
            let first = self.settled.insert(key);
            self.check(first, "an automatic write must not repeat or undo a choice");
        }
    }

    async fn frame(&mut self, mut frame: Vec<u8>) {
        self.app
            .handle_frame(&self.link, &mut frame, &mut self.startup)
            .await
            .unwrap();
        self.receive_automatic();
        for (key, ..) in &SETTINGS[1..] {
            self.settle_matching(key);
        }
    }

    async fn report(&mut self, key: &str) {
        let (key, code, _) = *SETTINGS.iter().find(|setting| setting.0 == key).unwrap();
        let value = self.airpods[key];
        self.steps.push(format!("report {key}={value}"));
        let flag = matches!(key, "personal" | "conversation" | "optimized");
        let byte = if flag { 2 - value } else { value };
        self.frame(vec![4, 0, 4, 0, 9, 0, code, byte, 0, 0, 0])
            .await;
    }

    async fn wear(&mut self, second: bool) {
        self.steps.push(format!("second AirPod in: {second}"));
        self.frame(vec![4, 0, 4, 0, 6, 0, 0, u8::from(!second)])
            .await;
    }

    async fn identify(&mut self) {
        self.steps.push("identify".into());
        let info = [&[4, 0, 4, 0, 0x1d, 0, 2, 0xd5, 0, 4, 0], &b"Demo\0"[..]].concat();
        self.frame([&info, MODEL.as_bytes(), b"\0Test\0"].concat())
            .await;
    }

    async fn settle(&mut self) {
        if self.startup.restore_at.is_some() {
            self.steps.push("settling interval ends".into());
            self.app
                .restore_listening(&mut self.startup, Some(&self.link))
                .await;
            self.receive_automatic();
            self.settle_matching("mode");
        }
    }

    /// Sends work again, as after a timeout that did not close the channel.
    fn recover(&mut self) {
        self.steps.push("sends work".into());
        (self.link, self.peer) = Link::local(self.device.clone()).unwrap();
    }

    /// The control channel closes and opens again. Bluetooth stays connected.
    fn retry(&mut self) {
        self.steps.push("AACP retry".into());
        self.recover();
        self.startup = Startup::default();
        self.app.reset("unavailable");
        self.app.reset("sync");
    }

    fn reconnect(&mut self, random: &mut Random) {
        self.steps.push("Bluetooth reconnect".into());
        let id = self.app.state.current.clone().unwrap();
        self.app.restore.rearm(&id);
        self.settled.clear();
        for (key, _, values) in SETTINGS {
            self.airpods.insert(key, values[random.below(2)]);
        }
        self.retry();
    }

    async fn request(&mut self, key: &str, value: u8) {
        let known: Vec<_> = self
            .app
            .state
            .session
            .device
            .settings
            .keys()
            .copied()
            .collect();
        let (mut req, mut reply) = request(key, value);
        req.target.clone_from(&self.app.state.current);
        self.app
            .request(req, Some(&self.link), &mut self.startup)
            .await
            .unwrap();
        let accepted = reply.try_recv().unwrap().is_ok();
        self.steps
            .push(format!("request {key}={value}: {accepted}"));
        let written = self.receive();
        self.settled.extend(written);
        if !accepted {
            return;
        }
        // A mode is saved once the AirPods confirm it.
        if let Some(key) = key.strip_prefix("remember.").filter(|key| *key != "mode") {
            self.check(self.saved().get(key) == Some(&value), "a choice was lost");
        }
        // An applied profile also settles the settings that already match it.
        for (name, ..) in SETTINGS {
            let profile = key == "profileApply"
                && matches!(name, "mode" | "level" | "personal" | "conversation")
                && known.contains(&name);
            if profile || key.trim_start_matches("remember.") == name {
                self.settled.insert(name);
            }
        }
    }

    /// The AirPods change a setting that is no longer waiting, for example with the stem.
    async fn change(&mut self, key: &'static str, value: u8) {
        if self.settled.contains(key) {
            self.steps.push(format!("AirPods change {key}={value}"));
            self.airpods.insert(key, value);
            self.report(key).await;
        }
    }

    async fn step(&mut self, random: &mut Random) {
        let (key, value) = random.setting();
        match random.below(13) {
            0..=2 => self.report(key).await,
            3 => self.change(key, value).await,
            4 => self.request(key, value).await,
            5 => self.request(&format!("remember.{key}"), value).await,
            6 => self.request("profileApply", 1).await,
            7 => self.identify().await,
            8 => self.settle().await,
            9 => self.wear(value > 0).await,
            10 => {
                self.steps.push("sends fail".into());
                self.peer.shutdown(Shutdown::Both).unwrap();
            }
            11 => self.recover(),
            _ if random.below(3) == 0 => self.reconnect(random),
            _ => self.retry(),
        }
    }

    /// Everything works, so nothing may be left to restore or to warn about.
    async fn finish(&mut self) {
        self.identify().await;
        self.wear(true).await;
        for (key, ..) in SETTINGS {
            self.report(key).await;
        }
        self.settle().await;
        for (key, value) in self.saved() {
            let restored =
                self.settled.contains(key.as_str()) || self.airpods[key.as_str()] == value;
            self.check(restored, &format!("saved {key}={value} was never restored"));
        }
        self.check(
            self.app.state.session.error.is_empty(),
            "no warning may outlive its cause",
        );
    }
}

fn preferences(pair: &Pair, random: &mut Random) -> Result<Preferences> {
    let mut prefs = Preferences::default();
    let id = pair.preference_key();
    // Pausing and notifications would reach the desktop.
    for key in ["pause", "popup"] {
        prefs.update(Some(id.clone()), key, 0)?;
    }
    for (key, _, values) in SETTINGS {
        if random.below(2) == 0 {
            prefs.remember_control(id.clone(), key, values[random.below(2)]);
        }
    }
    let mut capture = Session::new("ready", false);
    capture.device.model = Model::lookup(MODEL);
    for (code, byte) in [(0x0d, 3), (0x2e, 80), (0x26, 1), (0x28, 2)] {
        capture.report(&[4, 0, 4, 0, 9, 0, code, byte, 0, 0, 0]);
    }
    prefs.profiles.entry(id).or_default().save(1, &capture)?;
    Ok(prefs)
}

#[tokio::test]
async fn random_sequences_restore_each_saved_choice_once() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    for seed in 0..SEQUENCES {
        let mut random = Random(seed);
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup(MODEL).unwrap());
        app.state.demo = false;
        app.prefs = preferences(&pair, &mut random)?;
        let (link, peer) = Link::local(device.clone())?;
        let mut world = World {
            app,
            device: device.clone(),
            link,
            peer,
            startup: Startup::default(),
            airpods: BTreeMap::new(),
            settled: BTreeSet::new(),
            steps: vec![format!("seed {seed}")],
        };
        world.reconnect(&mut random);
        for _ in 0..STEPS {
            world.step(&mut random).await;
        }
        // The open AACP session must recover by itself. A new one would drop its warnings.
        world.recover();
        world.finish().await;
        world.retry();
        world.finish().await;
    }
    Ok(())
}
