mod bluez;
mod commands;
mod connection;
use connection::Restore;
mod controls;
mod demo;
mod forget;
mod hd;
mod listening;
mod output;
mod preferences;
mod publish;
mod readings;
pub use readings::connection_shown;
pub mod shortcuts;

use crate::{
    bluetooth::{self, Catalog, Link, Pair},
    ipc::{Published, Request},
    preferences::Preferences,
};
use anyhow::{Context, Result};
use plasmapods::audio::{self, Sink};
use plasmapods::{Model, Session};
use serde::Serialize;
use std::collections::HashMap;
use tokio::sync::{mpsc, watch};

#[derive(Default, Serialize)]
struct State {
    revision: u64,
    #[serde(rename = "sessionRevision")]
    session_revision: u64,
    #[serde(flatten)]
    microphone: crate::microphone::Microphone,
    #[serde(rename = "rememberedHD")]
    remembered_hd: Option<crate::microphone::Mode>,
    #[serde(rename = "hdMicOfferStandby")]
    hd_offer_standby: bool,
    #[serde(rename = "microphoneSide")]
    microphone_side: Option<u8>,
    #[serde(rename = "savedControls")]
    saved_controls: crate::preferences::Controls,
    #[serde(rename = "canRefresh")]
    can_refresh: bool,
    /// Older widgets offer the refresh only next to the one-AirPod switch.
    #[serde(rename = "canRefreshOne")]
    can_refresh_one: bool,
    #[serde(skip)]
    readback_at: Option<Instant>,
    #[serde(skip)]
    hd_ear_deadline: Option<Instant>,
    #[serde(skip)]
    hd_playback: &'static str,
    demo: bool,
    pairs: Vec<Pair>,
    current: Option<String>,
    indicator: bool,
    setup: bool,
    osd: bool,
    default_output: bool,
    restore: bool,
    profiles: crate::profiles::Profiles,
    history_enabled: bool,
    history: crate::history::View,
    proximity: bool,
    nearby_ids: Vec<String>,
    #[serde(rename = "keyRemovals")]
    key_removals: std::collections::BTreeMap<String, crate::proximity::Removal>,
    nearby: crate::proximity::Snapshots,
    #[serde(rename = "lidPopup")]
    lid_popup: bool,
    #[serde(rename = "pauseLast")]
    pause_last: bool,
    #[serde(rename = "duckMode")]
    duck_mode: u8,
    #[serde(rename = "duckResume")]
    duck_resume: bool,
    /// Seconds without speech reports. Widgets assume the earlier 30 seconds without it.
    #[serde(rename = "duckResumeLimit")]
    duck_resume_limit: u64,
    #[serde(rename = "autoConnect")]
    auto_connect: bool,
    #[serde(rename = "exportBattery")]
    export_battery: bool,
    battery_unavailable: bool,
    #[serde(flatten)]
    session: Session,
    name: String,
    modes: Vec<u8>,
    cycle_mask: u8,
    muted: bool,
    volume: Option<u8>,
    codec: String,
    popup: bool,
    /// When this connection became ready to announce, in Unix milliseconds.
    #[serde(rename = "connectedAt")]
    connected_at: Option<u64>,
    resume: bool,
    duck: u8,
    language: u8,
}

use tokio::time::{Duration, Instant, timeout};

pub async fn run(
    demo: Option<Vec<Model>>,
    tx: watch::Sender<Published>,
    rx: mpsc::Receiver<Request>,
    bus: &zbus::Connection,
) -> Result<()> {
    let mut app = App {
        state: State {
            demo: demo.is_some(),
            session: Session::new("starting", false),
            popup: true,
            ..State::default()
        },
        tx,
        rx,
        queued: None,
        bus,
        last_notice: None,
        preferred: None,
        restore: Restore::default(),
        prefs: Preferences::default(),
        nearby: crate::proximity::Service::new(bus),
        playback: Default::default(),
        history: Default::default(),
        conversation: None,
        volume_restore: HashMap::new(),
    };
    if let Some(model) = demo {
        return app.demo(model).await;
    }
    app.prefs = Preferences::load();
    app.apply_preferences();
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        let marker = std::path::Path::new(&dir).join("plasmapods-muted");
        app.state.microphone.mute = crate::microphone::Mute::restored(marker);
    }
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let result = tokio::select! {
        result = app.live() => result,
        _ = term.recv() => Ok(()),
        _ = interrupt.recv() => Ok(()),
    };
    app.stop_conversation();
    let restores = std::mem::take(&mut app.volume_restore);
    let restore = async {
        for restore in restores.into_values() {
            let _ = restore.await;
        }
    };
    let microphone = async {
        app.state.shutdown_hd().await;
        app.state.microphone.finish_reopening().await;
    };
    tokio::join!(restore, microphone);
    result
}

async fn wait_until(deadline: Option<Instant>) {
    match deadline {
        Some(when) => tokio::time::sleep_until(when).await,
        None => std::future::pending().await,
    }
}

async fn next_request(
    rx: &mut mpsc::Receiver<Request>,
    queued: &mut Option<Request>,
) -> Option<Request> {
    let mut req = match queued.take() {
        Some(req) => req,
        None => rx.recv().await?,
    };
    req.queue_slot.take();
    Some(req)
}

#[derive(Default)]
struct Startup {
    subscribed: bool,
    one_at: Option<Instant>,
    restore_at: Option<Instant>,
    restore_hd: bool,
}

struct App<'a> {
    state: State,
    tx: watch::Sender<Published>,
    rx: mpsc::Receiver<Request>,
    // A BlueZ owner change can cancel a scan or Connect after reading ahead.
    queued: Option<Request>,
    bus: &'a zbus::Connection,
    history: crate::history::History,
    playback: audio::Playback,
    conversation: Option<audio::Conversation>,
    // Each pair keeps its own pending restore until it reconnects.
    volume_restore: HashMap<bluer::Address, tokio::task::JoinHandle<Option<audio::Pending>>>,
    prefs: Preferences,
    nearby: crate::proximity::Service,
    preferred: Option<String>,
    restore: Restore,
    last_notice: Option<(bluer::Address, Instant)>,
}
impl App<'_> {
    fn reset(&mut self, status: &'static str) {
        if status == "radio" {
            self.state.pairs.clear();
            self.state.current = None;
            self.restore = Restore::default();
        }
        self.history.disconnect();
        if let Some(id) = &self.state.current
            && let Some(restore) = self.restore.pairs.get_mut(id)
        {
            restore.note_permissions(&self.state.session.device);
        }
        if self.state.demo {
            self.pair_restore().trigger = Default::default();
        }
        // The same Bluetooth connection can still resume a player paused on removal or by speech.
        if self
            .pair(self.state.current.as_deref())
            .is_ok_and(|pair| pair.connected)
        {
            let worn = self.state.session.device.worn;
            self.playback.interrupt_conversation(worn);
        } else {
            self.playback = Default::default();
        }
        self.stop_conversation();
        self.state = State {
            revision: self.state.revision,
            session_revision: self.state.next_session_revision(),
            demo: self.state.demo,
            pairs: std::mem::take(&mut self.state.pairs),
            current: self.state.current.take(),
            session: Session::new(status, false),
            microphone: self.state.microphone.released(),
            ..Default::default()
        };
        if status == "unavailable"
            && let Ok(pair) = self.pair(self.state.current.as_deref())
        {
            self.state.name = pair.name.clone();
        }
        self.apply_preferences();
    }
    fn pair(&self, id: Option<&str>) -> Result<&Pair> {
        self.state
            .pairs
            .iter()
            .find(|p| Some(p.id.as_str()) == id)
            .context("Device unavailable")
    }
    fn preference_key(&self) -> Option<String> {
        self.pair(self.state.current.as_deref())
            .ok()
            .map(Pair::preference_key)
    }

    async fn run_link(
        &mut self,
        link: &Link,
        mut disconnected: impl Future<Output = ()> + Unpin,
        catalog: &mut Catalog<'_>,
    ) -> Result<()> {
        use futures_util::StreamExt;
        let updates = catalog.updates();
        let mut frame = [0; 4096];
        let mut stereo_losses = 0;
        self.state.wait_for_ear_report();
        self.start_conversation(link.device.address());
        let mut battery = crate::battery_provider::Provider::new(&link.device);
        let mut sink = audio::monitor(link.device.address());
        let cards = sink.clone();
        let mut recovery = output::CardRecovery::default();
        let applications = crate::profiles::applications(self.bus, link.device.address());
        futures_util::pin_mut!(applications, updates);
        let sync_deadline = Instant::now() + Duration::from_secs(12);
        let mut mute_changed = self.state.microphone.mute.watch();
        let mut startup = Startup {
            restore_hd: true,
            ..Startup::default()
        };
        loop {
            recovery.observe(self.missing_card_since(&cards));
            tokio::select! {
                n = self.state.microphone.input().control(link, &mut frame) => match n {
                    Ok(Some(size)) => self.handle_frame(link, &mut frame[..size], &mut startup).await?,
                    Ok(None) => self.state.microphone.stop_stray_stream(link).await,
                    Err(error) => return bluetooth::finish_after_read_error(error, &mut disconnected).await,
                },
                _ = wait_until(self.state.readback_at), if self.state.session.pending_mode().is_none() => self.request_missing_reports(link).await,
                _ = wait_until(self.state.hd_ear_deadline) => self.state.hd_ear_deadline = None,
                _ = wait_until(self.edit_deadline()) => self.expire_edits(),
                _ = wait_until(startup.one_at) => self.restore_one(&mut startup, Some(link)).await,
                _ = wait_until(startup.restore_at) => {
                    self.restore_listening(&mut startup, Some(link)).await;
                }
                Some(req) = next_request(&mut self.rx, &mut self.queued) => {
                    if self.request(req, Some(link), &mut startup).await? {return Ok(());}
                }
                change = self.state.microphone.changed() => {
                    self.state.advance_hd(change, link, &sink).await;
                    self.hold_conversation_for_hd().await;
                }
                () = mute_changed() => {}
                _ = &mut disconnected => return Ok(()),
                Some(update) = updates.next() => if !self.refresh_pairs(update) {
                    return Ok(());
                },
                Some(app) = applications.next(), if self.rules_enabled(&startup) => {
                    self.on_application(app, Some(link), Some(&mut startup)).await;
                }
                _ = self.nearby.changed() => {},
                _ = self.state.history.expired() => {},
                unavailable = battery.unavailable() => self.state.battery_unavailable = unavailable,
                result = sink.changed() => {
                    result.context("Audio monitor stopped")?;
                    self.sync_audio(sink.borrow_and_update().sink.as_ref());
                }
                () = recovery.request_profiles(&link.device, &cards) => self.pair_restore().audio_done = true,
                _ = tokio::time::sleep_until(sync_deadline), if self.state.session.status == "sync" => self.state.session.expire()?,
            }
            self.state
                .refresh_hd_output(link, &sink, &mut stereo_losses, &mut startup.restore_hd)
                .await?;
            self.sync_hd(link, &mut startup.restore_hd).await?;
            battery.update(self.state.export_battery, &self.state.session.device);
            self.publish()?;
        }
    }

    fn rules_enabled(&self, startup: &Startup) -> bool {
        startup.restore_at.is_none()
            && self.state.profiles.automated()
            && self.state.session.device.settings.contains_key("mode")
            && self.state.session.device.supports("mode")
            && !self.waiting()
    }

    fn waiting(&self) -> bool {
        self.state.session.pending_mode().is_some() || self.state.session.status == "sync"
    }

    async fn hold_conversation_for_hd(&mut self) {
        if self.state.microphone.requested()
            && let Some(worker) = &self.conversation
        {
            worker.cancel_pending().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{lifecycle::claim, *};

    struct SilentLink;
    impl crate::microphone::Transport for SilentLink {
        async fn transmit(&self, _: &[u8]) -> Result<()> {
            panic!("Showing the HD option must not send microphone commands")
        }
    }

    #[tokio::test]
    async fn saved_hd_waits_for_a_worn_bud_after_opening_the_case() {
        use crate::microphone::Mode;
        let mut state = State {
            remembered_hd: Some(Mode::Stereo),
            ..Default::default()
        };
        state.wait_for_ear_report();
        state.session.device.model = Model::lookup("A3053");
        let mut pending = true;
        for (primary, expected) in [(2, None), (1, None), (0, Some(Mode::Stereo)), (0, None)] {
            state.session.report(&[4, 0, 4, 0, 6, 0, primary, 2]);
            state.refresh_microphone(&SilentLink, true).await.unwrap();
            // An app that opens the input waits for the same report.
            assert_eq!(*state.microphone.unworn.borrow(), primary != 0);
            assert!(state.microphone.can_enable());
            assert_eq!(state.due_hd(&mut pending), expected);
        }
    }

    #[tokio::test]
    async fn missing_ear_report_delays_only_automatic_hd() {
        use crate::microphone::Mode;
        let mut state = State {
            remembered_hd: Some(Mode::Plain),
            ..Default::default()
        };
        state.session.status = "ready";
        state.wait_for_ear_report();
        state.session.device.model = Model::lookup("A3056");
        state.refresh_microphone(&SilentLink, true).await.unwrap();
        let mut pending = true;
        assert_eq!(state.due_hd(&mut pending), None);
        assert!(state.microphone.can_enable());
        state.hd_ear_deadline = None;
        assert_eq!(state.due_hd(&mut pending), Some(Mode::Plain));
        assert_eq!(state.due_hd(&mut pending), None);
    }

    #[tokio::test]
    async fn saved_hd_returns_when_stereo_comes_back_on_the_same_connection() {
        use crate::microphone::Mode;
        let mut state = State {
            remembered_hd: Some(Mode::Stereo),
            ..Default::default()
        };
        state.session.status = "ready";
        state.session.device.model = Model::lookup("A3048");
        let mut pending = true;
        for stereo in [true, false, true] {
            state.refresh_microphone(&SilentLink, stereo).await.unwrap();
            assert_eq!(state.due_hd(&mut pending), stereo.then_some(Mode::Stereo));
            assert_eq!(state.due_hd(&mut pending), None);
        }
    }

    struct Written(std::cell::RefCell<Vec<u8>>);
    impl crate::microphone::Transport for Written {
        async fn transmit(&self, packet: &[u8]) -> Result<()> {
            self.0.borrow_mut().push(packet[7]);
            anyhow::bail!("Lost")
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_stem_mutes_only_while_an_app_records() {
        use crate::microphone::Request;
        let press = |kind| [4, 0, 4, 0, 0x19, 0, kind, 1];
        let shown = |state: &State| {
            serde_json::to_value(&state.microphone).unwrap()["hdMicMuted"].as_bool()
        };
        let link = Written(Default::default());
        let mut state = State::default();
        state.session.device.model = Model::lookup("A3048");
        state.microphone.demo(true);
        state.sync_mute_press(&link).await;
        assert_eq!(shown(&state), None);

        state.microphone.set(Request::Enable, None).await.unwrap();
        for _ in 0..2 {
            state.sync_mute_press(&link).await;
        }
        assert_eq!(shown(&state), Some(false));
        for muted in [true, false, true] {
            // The AirPods can report one press twice.
            for _ in 0..2 {
                assert!(state.mute_by_press(&press(5)));
                assert_eq!(shown(&state), Some(muted));
            }
            tokio::time::advance(Duration::from_millis(350)).await;
        }
        // Track changes and other packets stay with the player.
        assert!(!state.mute_by_press(&press(6)));
        assert!(!state.mute_by_press(&[4, 0, 4, 0, 6, 0, 0, 0]));
        assert_eq!(shown(&state), Some(true));

        state.microphone.set(Request::Off, None).await.unwrap();
        state.sync_mute_press(&link).await;
        assert_eq!(shown(&state), None);
        assert_eq!(*link.0.borrow(), [1, 0], "a failed write is not repeated");
        // The AirPods never got the last one. Their next report repeats it.
        assert!(!state.mute_by_press(&press(5)), "the player gets it");
        for _ in 0..2 {
            state.sync_mute_press(&link).await;
        }
        assert_eq!(*link.0.borrow(), [1, 0, 0]);
        // A double press with track changes on is not stray.
        state.session.device.mark_sent("stem", 1);
        assert!(!state.mute_by_press(&press(6)));
        state.sync_mute_press(&link).await;
        assert_eq!(*link.0.borrow(), [1, 0, 0]);

        // Another pair can take over before the next round of the loop.
        state.microphone.set(Request::Enable, None).await.unwrap();
        state.sync_mute_press(&link).await;
        assert_eq!(link.0.borrow().last(), Some(&7));
        state.pause_hd(&link, &mut false).await;
        assert_eq!(link.0.borrow().last(), Some(&6));

        // Without a reading, the widget shows the saved choice for calls.
        state.saved_controls.insert("calls".into(), 1);
        state.session.device.mark_sent("stem", 0);
        state.microphone.set(Request::Enable, None).await.unwrap();
        state.sync_mute_press(&link).await;
        assert_eq!(link.0.borrow().last(), Some(&2));
        assert!(!state.mute_by_press(&press(5)));
        assert!(state.mute_by_press(&press(6)));
        assert_eq!(shown(&state), Some(true));
    }

    #[tokio::test]
    async fn hd_returns_after_a_failed_switch() {
        use crate::microphone::{Mode, Request, Transport};
        struct StopLink;
        impl Transport for StopLink {
            async fn transmit(&self, _: &[u8]) -> Result<()> {
                Ok(())
            }
        }
        let mut state = State {
            remembered_hd: Some(Mode::Stereo),
            ..Default::default()
        };
        state.session.status = "ready";
        state.session.device.model = Model::lookup("A3048");
        state.refresh_microphone(&SilentLink, true).await.unwrap();
        for (request, expected) in [(Request::Off, None), (Request::Enable, Some(Mode::Stereo))] {
            state.microphone.set(request, None).await.unwrap();
            let mut pending = false;
            state.pause_hd(&StopLink, &mut pending).await;
            // The switch failed, so the same link keeps running.
            assert_eq!(state.due_hd(&mut pending), expected);
        }

        state.remembered_hd = None;
        state.session.device.worn = Some(0);
        let data = serde_json::json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1",
            "properties":{"bluetooth.protocol":"a2dp_sink","device.id":"86","object.id":"99"},"mute":false,
            "volume":{"left":{"value":100},"right":{"value":100}}});
        let mut output = Sink::select(&[data], "00:11:22:33:44:55").unwrap();
        let (tx, rx) = watch::channel(audio::Output::default());
        let mut losses = 0;
        tx.send_if_modified(|s| s.update(Some(output.clone())));
        for (mode, lost) in [
            (Mode::Plain, false),
            (Mode::Stereo, false),
            (Mode::Plain, true),
        ] {
            state
                .microphone
                .set(Request::Session(mode), None)
                .await
                .unwrap();
            let mut pending = false;
            state.pause_hd(&StopLink, &mut pending).await;
            // A volume change is harmless. Losing stereo and getting it back
            // while the switch is in flight ends session-only permission.
            if lost {
                tx.send_if_modified(|s| s.update(None));
            }
            output.volume += 1;
            tx.send_if_modified(|s| s.update(Some(output.clone())));
            state
                .refresh_hd_output(&SilentLink, &rx, &mut losses, &mut pending)
                .await
                .unwrap();
            assert_eq!(*state.microphone.card.borrow(), Some(86));
            assert!(state.microphone.can_enable());
            assert_eq!(state.due_hd(&mut pending), (!lost).then_some(mode));
            assert_eq!(state.due_hd(&mut pending), None);
        }
    }

    #[test]
    fn playback_keeps_the_microphone_on_except_on_airpods_5() {
        let sink = |state| {
            let data = serde_json::json!({"index":42,"name":"bluez_output.00_11_22_33_44_55.1",
                "state":state,"properties":{"bluetooth.protocol":"a2dp_sink"},"mute":false,
                "volume":{"left":{"value":100},"right":{"value":100}}});
            Sink::select(&[data], "00:11:22:33:44:55").unwrap()
        };
        let mut state = State::default();
        for (number, expected) in [
            ("A3531", false),
            ("A3532", false),
            ("A3533", false),
            ("A3439", false),
            ("A3440", false),
            ("A3441", false),
            ("A3053", true),
            ("A3056", true),
            ("A3048", true),
            ("A3064", true),
        ] {
            state.session.device.model = Some(Model::lookup(number).unwrap());
            let holds = [Some(sink("RUNNING")), Some(sink("SUSPENDED")), None]
                .map(|sink| state.playback_holds_hd(sink.as_ref()));
            assert_eq!(holds, [expected, false, false], "{number}");
        }
    }

    #[tokio::test]
    async fn hd_trial_requires_a_known_older_model_and_stereo() -> Result<()> {
        for number in [
            "A1523", "A2031", "A2565", "A2084", "A2096", "A3184", "A3048", "?",
        ] {
            let mut state = State::default();
            state.session.device.model = Model::lookup(number);
            for (status, stereo) in [("sync", true), ("ready", true), ("ready", false)] {
                state.session.status = status;
                state.refresh_microphone(&SilentLink, stereo).await?;
                let json = serde_json::to_value(&state.microphone)?;
                let trial = status == "ready" && stereo && !matches!(number, "A3048" | "?");
                assert_eq!(
                    json.get("hdMicTrial").is_some(),
                    trial,
                    "{number} {status} {stereo}"
                );
                if trial {
                    assert!(json["hdMic"].is_null());
                    assert_eq!(
                        json["hdMicTrial"],
                        serde_json::json!({"aac":false,"opus":false,"dictation":false})
                    );
                }
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn hd_microphone_is_offered_without_starting_capture() {
        let mut state = State::default();
        state.session.status = "ready";
        state.refresh_microphone(&SilentLink, true).await.unwrap();
        assert!(serde_json::to_value(&state.microphone).unwrap()["hdMic"].is_null());
        state.session.device.model = Model::lookup("A3048");
        state.refresh_microphone(&SilentLink, true).await.unwrap();
        assert_eq!(
            serde_json::to_value(&state.microphone).unwrap()["hdMic"],
            "off"
        );
        state.refresh_microphone(&SilentLink, false).await.unwrap();
        assert!(serde_json::to_value(&state.microphone).unwrap()["hdMic"].is_null());
    }

    // AirPods 2 sent no 0x58 audio after START in #214. Apple lists studio
    // recording only for firmware on newer models.
    #[tokio::test]
    async fn hd_microphone_is_offered_only_on_models_that_can_record() {
        let hd = |state: &State| serde_json::to_value(&state.microphone).unwrap()["hdMic"].clone();
        for (number, offered) in [("A2031", false), ("A2096", false), ("A3048", true)] {
            let mut state = State::default();
            state.session.status = "ready";
            state.session.device.model = Model::lookup(number);
            state.refresh_microphone(&SilentLink, true).await.unwrap();
            assert_eq!(hd(&state).is_null(), !offered, "{number}");
            state.remembered_hd = Some(crate::microphone::Mode::Plain);
            let mut pending = true;
            assert_eq!(state.due_hd(&mut pending).is_some(), offered, "{number}");
            assert!(state.remembered_hd.is_some(), "{number}");
            let mut demo = State::default();
            demo.simulate(Model::lookup(number).unwrap());
            assert_eq!(hd(&demo).is_null(), !offered, "demo {number}");
        }
    }

    #[test]
    fn only_a_bluetooth_reconnect_rearms_the_preset() {
        let mut pair = Pair::simulated(0, Model::lookup("A3048").unwrap());
        let mut presets = Restore::default();
        assert!(claim(&mut presets, &pair.id));
        presets.observe(std::slice::from_ref(&pair));
        assert!(!claim(&mut presets, &pair.id));
        pair.connected = false;
        presets.observe(&[pair.clone()]);
        pair.connected = true;
        presets.observe(std::slice::from_ref(&pair));
        assert!(claim(&mut presets, &pair.id));
    }

    #[test]
    fn active_pair_survives_failed_refresh_and_tracks_alias_changes() {
        let model = Model::lookup("A3048").unwrap();
        let mut current = Pair::simulated(0, model);
        let other = Pair::simulated(1, model);
        let mut state = State {
            current: Some(current.id.clone()),
            pairs: vec![current.clone()],
            name: "AACP name".into(),
            session: Session::new("ready", true),
            ..Default::default()
        };
        assert!(state.update_pairs(Err(anyhow::anyhow!("timeout"))));
        assert_eq!(state.pairs.len(), 1);
        assert!(state.update_pairs(Ok(Some(vec![other.clone(), current.clone()]))));
        assert_eq!(state.name, "AACP name");
        current.name = "New alias".into();
        assert!(state.update_pairs(Ok(Some(vec![current.clone()]))));
        assert_eq!(state.name, "New alias");
        assert_eq!(state.session.status, "ready");

        current.connected = false;
        assert!(!state.update_pairs(Ok(Some(vec![current]))));
        assert!(!state.update_pairs(Ok(Some(vec![other]))));
        assert!(!state.update_pairs(Ok(None)));
    }
}

#[cfg(test)]
#[path = "../tests/common/session_lifecycle.rs"]
pub(crate) mod lifecycle;

#[cfg(test)]
pub(crate) use connection::isolated_bluez;
