//! Random sequences of the events that decide what a reconnect restores.
//!
//! Simulated AirPods receive the real AACP writes over a local socket. The rules
//! below hold after every step, whatever the order (ADR-0003):
//!
//! 1. The session sends a saved choice on its own at most once per Bluetooth connection.
//! 2. It never does so after an explicit choice for the same setting.
//! 3. Once the AirPods are ready and the link works, no saved choice is left behind.
//! 4. A cycle with Off and Noise Cancellation with one AirPod need permission.
//! 5. An app rule leaves pending choices alone. Only an opted-in HD microphone returns.
//!
//! A failure prints its seed and its steps. The same seed always repeats them.
use super::{
    super::{
        lifecycle::{app, ready_pair, request, shown_error},
        *,
    },
    tests::isolated_bluez,
    *,
};
use crate::microphone::Mode;
use std::{
    collections::{BTreeMap, BTreeSet},
    net::Shutdown,
    os::unix::net::UnixDatagram,
};

const SEQUENCES: usize = 500;
const STEPS: usize = 40;
const MODEL: &str = "A3063";
/// Each setting with its AACP code and the values used here.
pub(super) const SETTINGS: [(&str, u8, [u8; 2]); 9] = [
    ("mode", 0x0d, [2, 3]),
    ("press", 0x17, [0, 2]),
    ("swipe", 0x25, [0, 1]),
    ("conversation", 0x28, [0, 1]),
    ("level", 0x2e, [0, 80]),
    ("optimized", 0x3b, [0, 1]),
    ("allowOff", 0x34, [0, 1]),
    ("cycle", 0x1a, [6, 7]),
    ("one", 0x1b, [0, 1]),
];

const MUSIC: [(&str, u8); 3] = [("conversation", 0), ("level", 80), ("mode", 3)];

// Flags encode On as 1 and Off as 2, in both directions.
pub(super) fn wire_value(key: &str, value: u8) -> u8 {
    match key {
        "swipe" | "conversation" | "optimized" | "allowOff" | "one" => 2 - value,
        _ => value,
    }
}

pub(super) fn reading(key: &str, value: u8) -> [u8; 11] {
    let code = SETTINGS.iter().find(|setting| setting.0 == key).unwrap().1;
    [4, 0, 4, 0, 9, 0, code, wire_value(key, value), 0, 0, 0]
}

pub(super) fn identity() -> Vec<u8> {
    let info = [&[4, 0, 4, 0, 0x1d, 0, 2, 0xd5, 0, 4, 0], &b"Demo\0"[..]].concat();
    [&info, MODEL.as_bytes(), b"\0Test\0"].concat()
}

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
    stereo: bool,
    ear_timeout: bool,
    hd_restored: bool,
    sends_fail: bool,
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
    fn settle_matching(&mut self, key: &'static str, saved: &Controls) {
        let device = &self.app.state.session.device;
        let Some(reading) = device.settings.get(key) else {
            return;
        };
        if saved.get(key) == Some(reading) {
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
            let value = wire_value(key, byte);
            self.steps.push(format!("  AirPods receive {key}={value}"));
            self.airpods.insert(key, value);
            let device = &self.app.state.session.device;
            // Check the order of the writes, not what the service knows once all are out.
            let allowed = |name| self.airpods.get(name) == Some(&1);
            match (*key, value, device.worn) {
                ("cycle", mask, _) if mask & 1 != 0 => {
                    self.check(allowed("allowOff"), "cycle includes Off without permission");
                }
                ("mode", 2, Some(1)) => self.check(
                    allowed("one"),
                    "noise cancellation with one AirPod needs permission",
                ),
                _ => {}
            }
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
        if self.app.state.session.device.model.is_none() {
            return;
        }
        let saved = self.saved();
        for (key, ..) in &SETTINGS[1..] {
            self.settle_matching(key, &saved);
        }
        let device = &self.app.state.session.device;
        // An explicitly disabled permission cancels a cycle that requires Off.
        let permission = saved.get("allowOff").or(device.settings.get("allowOff"));
        if saved.get("cycle") == Some(&7) && permission == Some(&0) {
            self.settled.insert("cycle");
        }
    }

    async fn report(&mut self, key: &str) {
        let value = self.airpods[key];
        self.steps.push(format!("report {key}={value}"));
        self.frame(reading(key, value).to_vec()).await;
    }

    async fn wear(&mut self, worn: usize) {
        self.steps.push(format!("wear {worn}"));
        self.frame(vec![
            4,
            0,
            4,
            0,
            6,
            0,
            u8::from(worn == 0),
            u8::from(worn < 2),
        ])
        .await;
    }

    async fn identify(&mut self) {
        self.steps.push("identify".into());
        self.frame(identity()).await;
    }

    async fn settle(&mut self) {
        if self.startup.one_at.is_some() {
            self.steps.push("one-AirPod deadline".into());
            self.app
                .restore_one(&mut self.startup, Some(&self.link))
                .await;
            self.receive_automatic();
        }
        if self.startup.restore_at.is_some() {
            self.steps.push("settling interval ends".into());
            self.app
                .restore_listening(&mut self.startup, Some(&self.link))
                .await;
            self.receive_automatic();
            self.settle_matching("mode", &self.saved());
        }
    }

    /// Sends work again, as after a timeout that did not close the channel.
    fn recover(&mut self) {
        self.sends_fail = false;
        self.steps.push("sends work".into());
        (self.link, self.peer) = Link::local(self.device.clone()).unwrap();
    }

    /// The control channel closes and opens again. Bluetooth stays connected.
    fn retry(&mut self) {
        self.steps.push("AACP retry".into());
        self.recover();
        self.startup = Startup {
            restore_hd: true,
            ..Default::default()
        };
        self.hd_restored = false;
        self.ear_timeout = false;
        self.app.reset("unavailable");
        self.app.reset("sync");
        self.app.state.wait_for_ear_report();
    }

    fn reconnect(&mut self, random: &mut Random) {
        self.steps.push("Bluetooth reconnect".into());
        self.app.reset_connection_state();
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
        if key == "profileApply" {
            self.settled.extend(
                MUSIC
                    .map(|(key, _)| key)
                    .into_iter()
                    .filter(|key| known.contains(key)),
            );
            return;
        }
        let name = key.trim_start_matches("remember.");
        if name == "allowOff" && self.saved().get("cycle") == Some(&7) {
            self.settled.insert("cycle");
        }
        let setting = SETTINGS.iter().find(|setting| setting.0 == name).unwrap();
        self.settled.insert(setting.0);
    }

    /// The AirPods change a setting that is no longer waiting, for example with the stem.
    async fn change(&mut self, key: &'static str, value: u8) {
        if self.settled.contains(key) {
            // After a reversal the external change could look like a late reply
            // to the first write. Confirm the latest permission first (ADR-0002).
            let edits = &self.app.state.session.device.pending_edits;
            if matches!(key, "allowOff" | "one") && edits.control(key).is_some() {
                self.report(key).await;
            }
            self.steps.push(format!("AirPods change {key}={value}"));
            self.airpods.insert(key, value);
            self.report(key).await;
        }
    }

    /// Switch from an unassigned player to Music, which has a Transparency profile.
    async fn music(&mut self) {
        if !self.app.rules_enabled(&self.startup) {
            return;
        }
        self.steps.push("other app, then Music".into());
        let device = &self.app.state.session.device;
        let confirmed = |key: &str| {
            device.settings.contains_key(key) && device.pending_edits.control(key).is_none()
        };
        let eligible: Vec<_> = MUSIC
            .into_iter()
            .filter(|(key, _)| confirmed(key))
            .collect();
        let changes: Vec<_> = eligible
            .iter()
            .copied()
            .filter(|(key, value)| device.settings.get(key) != Some(value))
            .collect();
        for name in ["other", "music"] {
            self.app
                .on_application(Some(name.into()), Some(&self.link), Some(&mut self.startup))
                .await;
            self.app.publish().unwrap();
        }
        let written = self.receive();
        let failed = self.sends_fail && !changes.is_empty();
        let warned = shown_error(&mut self.app) == "Could not apply listening profile";
        self.check(
            warned == failed,
            "only a failed app rule should show the profile warning",
        );
        if failed {
            return;
        }
        self.check(
            written.len() == changes.len(),
            "app rule must change only confirmed settings",
        );
        for (key, value) in changes {
            self.check(
                written.contains(&key) && self.airpods[key] == value,
                "rule must send the assigned profile",
            );
        }
        self.settled
            .extend(eligible.into_iter().map(|(key, _)| key));
    }

    /// Check the restore decision without opening a microphone or touching audio.
    async fn hd(&mut self) {
        let saved = self
            .app
            .prefs
            .get(self.app.preference_key().as_deref())
            .remembered_hd;
        let state = &mut self.app.state;
        state
            .refresh_microphone(&self.link, self.stereo)
            .await
            .unwrap();
        self.hd_restored &= self.stereo;
        let worn = state
            .session
            .device
            .worn
            .map_or(self.ear_timeout, |n| n > 0);
        let ready = self.stereo && state.session.device.model.is_some() && worn;
        let expected = saved.filter(|_| ready && !self.hd_restored);
        let actual = state.due_hd(&mut self.startup.restore_hd);
        self.check(
            actual == expected,
            "HD must return once, with consent, stereo and wear",
        );
        self.hd_restored |= actual.is_some();
    }

    async fn step(&mut self, random: &mut Random) {
        let (key, value) = random.setting();
        match random.below(17) {
            0..=2 => self.report(key).await,
            3 => self.change(key, value).await,
            4 => self.request(key, value).await,
            5 => self.request(&format!("remember.{key}"), value).await,
            6 => self.request("profileApply", 1).await,
            7 => self.identify().await,
            8 => self.settle().await,
            9 => self.wear(random.below(3)).await,
            10 => {
                self.sends_fail = true;
                self.steps.push("sends fail".into());
                self.peer.shutdown(Shutdown::Both).unwrap();
            }
            11 => self.recover(),
            12 => self.music().await,
            13 => {
                self.stereo = !self.stereo;
                self.steps.push(format!("stereo: {}", self.stereo));
            }
            14 => {
                self.steps.push("ear deadline".into());
                self.app.state.hd_ear_deadline = None;
                self.ear_timeout = true;
            }
            15 => self.report("mode").await,
            _ if random.below(3) == 0 => self.reconnect(random),
            _ => self.retry(),
        }
        self.hd().await;
        // Like the session loop. Warnings that start in one step have no order between them.
        self.app.publish().unwrap();
    }

    /// Everything works, so nothing may be left to restore or to warn about.
    async fn finish(&mut self) {
        self.identify().await;
        self.wear(2).await;
        self.stereo = true;
        self.hd().await;
        for (key, ..) in SETTINGS {
            self.report(key).await;
        }
        // A later AirPods change can unlock the cycle, but only after the saved
        // permission itself was observed or delivered.
        if !self.settled.contains("cycle") && self.saved().get("allowOff") == Some(&1) {
            self.change("allowOff", 1).await;
        }
        self.settle().await;
        self.report("mode").await;
        if self.app.rules_enabled(&self.startup) {
            self.app
                .on_application(
                    Some("other".into()),
                    Some(&self.link),
                    Some(&mut self.startup),
                )
                .await;
        }
        for (key, value) in self.saved() {
            let restored =
                self.settled.contains(key.as_str()) || self.airpods[key.as_str()] == value;
            self.check(restored, &format!("saved {key}={value} was never restored"));
        }
        let warning = shown_error(&mut self.app);
        self.check(warning.is_empty(), "no warning may outlive its cause");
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
    for (key, value) in MUSIC {
        capture.report(&reading(key, value));
    }
    prefs.remember_hd(
        id.clone(),
        [None, Some(Mode::Plain), Some(Mode::Stereo)][random.below(3)],
    );
    let profiles = prefs.profiles.entry(id).or_default();
    profiles.save(1, &capture)?;
    profiles.bind("1:music")?;
    Ok(prefs)
}

#[tokio::test]
async fn random_sequences_restore_each_saved_choice_once() -> Result<()> {
    let Some((bus, session)) = isolated_bluez().await? else {
        return Ok(());
    };
    let device = session.adapter("hci0")?.device(bluer::Address([1; 6]))?;
    // Keep a matching profile (719), a matching mode (1117), the failed cycle
    // from #362 (4464) and an external Allow Off change after a reversal (118685).
    for seed in [719, 1117, 4464, 118685]
        .into_iter()
        .chain(0..)
        .take(SEQUENCES)
    {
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
            stereo: true,
            ear_timeout: false,
            hd_restored: false,
            sends_fail: false,
            steps: vec![format!("seed {seed}")],
        };
        world.reconnect(&mut random);
        for _ in 0..STEPS {
            world.step(&mut random).await;
        }
        // The open AACP session must recover by itself. A new one would drop its warnings.
        world.recover();
        world.finish().await;
        // A saved mode that already matched must leave a later stem change alone.
        let other_mode = if world.airpods["mode"] == 2 { 3 } else { 2 };
        world.change("mode", other_mode).await;
        if world.saved().contains_key("mode") {
            world.check(
                world.airpods["mode"] == other_mode,
                "stem change was skipped",
            );
        }
        world.retry();
        world.finish().await;
    }
    Ok(())
}
