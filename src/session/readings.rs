use super::{App, Duration, Instant, Link, Startup};
use anyhow::Result;
use plasmapods::audio;
use std::sync::{Mutex, PoisonError};
use tokio::sync::oneshot;

const CARD_WAIT: Duration = Duration::from_millis(1500);

/// Answers skip the request queue, which a slow write to the AirPods can hold for longer
/// than the notification waits. A late answer must never undo an earlier match.
static PENDING: Mutex<Vec<(u64, oneshot::Sender<()>)>> = Mutex::new(Vec::new());

pub fn connection_shown(at: u64) {
    let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    // A card for a later connection covers this one too, within the same short window.
    let covered = at.saturating_sub(CARD_WAIT.as_millis() as u64)..=at;
    for (_, shown) in pending.extract_if(.., |(start, _)| covered.contains(start)) {
        let _ = shown.send(());
    }
}

fn unless_shown(at: u64, notice: impl Future<Output = ()>) -> impl Future<Output = ()> {
    // Register before publishing the state, even if the task has yet to run.
    let (shown, answer) = oneshot::channel();
    let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    pending.retain(|(_, tx)| !tx.is_closed());
    pending.push((at, shown));
    async move {
        if tokio::time::timeout(CARD_WAIT, answer).await.is_err() {
            notice.await;
        }
    }
}

impl App<'_> {
    pub(super) async fn handle_frame(
        &mut self,
        link: &Link,
        data: &mut [u8],
        startup: &mut Startup,
    ) -> Result<()> {
        if data.starts_with(&[4, 0, 4, 0, 0x31, 0]) {
            self.nearby.receive(link.device.address(), data);
            zeroize::Zeroize::zeroize(data);
            return Ok(());
        }
        if !startup.subscribed && data.starts_with(&[1, 0, 4, 0]) {
            startup.subscribed = true;
            link.subscribe().await?;
        }
        // Allow initial reports to settle once, unless a manual command intervenes.
        let waiting_for_model = self.state.session.device.model.is_none();
        self.state.microphone.uplink_report(data);
        self.report(link, data).await;
        // Until the model is known, every waiting control would look unsupported.
        if self.state.session.device.model.is_some() {
            if waiting_for_model {
                self.initialize_hd();
                self.replay_saved(Some(link), startup).await;
            } else {
                self.retry_waiting(startup, Some(link)).await;
            }
            self.settle_microphone_side();
        }
        self.schedule_restore(startup);
        Ok(())
    }

    async fn report(&mut self, link: &Link, frame: &[u8]) {
        let address = link.device.address();
        let before = self.state.session.device.worn;
        if self.press(address, frame).await {
            return;
        }
        let device = &self.state.session.device;
        let was_disabled = device.conversation_disabled();
        let Some(event) = self.state.session.report(frame) else {
            self.conversation_event(frame).await;
            return;
        };
        if !was_disabled && self.state.session.device.conversation_disabled() {
            self.restore_volume().await;
        }
        self.confirm_manual_mode(event.mode);
        self.update_readings(frame);
        if event.connected {
            self.on_ready(link).await;
        }
        if let Some(level) = self.low_charge(frame) {
            tokio::spawn(audio::notify(self.state.language, Some(level)));
        }
        self.wear_change(address, before, event.pause).await;
    }

    pub(super) fn update_readings(&mut self, frame: &[u8]) {
        if frame.starts_with(&[4, 0, 4, 0, 0x1d, 0])
            && let Some(alias) = &self.state.session.device.details.alias
        {
            self.state.name.clone_from(alias);
        }
        if frame.starts_with(&[4, 0, 4, 0, 4, 0]) {
            // The history remembers a failed write until the next one succeeds.
            let _ = self.record_battery();
        }
        self.settle_rule();
    }

    pub(super) fn low_charge(&mut self, frame: &[u8]) -> Option<u8> {
        // Other reports leave cached levels that are not news.
        if !self.state.session.alerts || !frame.starts_with(&[4, 0, 4, 0, 4, 0]) {
            return None;
        }
        let shown = &mut self.restore.pair(self.state.current.as_deref()).alerts;
        shown.update(&self.state.session.device)
    }

    async fn on_ready(&mut self, link: &Link) {
        if self.state.proximity {
            let sent = link.send(crate::proximity::REQUEST).await;
            self.pair_restore().keys_failed = sent.is_err();
        }
        self.note_connection(link.device.address());
    }

    fn note_connection(&mut self, address: bluer::Address) {
        if self.connection_notice_due(address) {
            self.pair_restore().unannounced = true;
        }
    }

    /// Lets the widget show its card. Call it just before the state goes out, since restoring
    /// settings can delay that by seconds. A widget that is missing or older than this field does
    /// not answer, and one that loads late ignores a connection older than a second.
    pub(super) fn announce_connection(&mut self) {
        if self.state.session.status != "ready"
            || !std::mem::take(&mut self.pair_restore().unannounced)
        {
            return;
        }
        // The pair due for an announcement may have left before it went out.
        if !self.state.popup {
            return;
        }
        let at = crate::proximity::now_ms();
        self.state.connected_at = Some(at);
        if !self.state.demo {
            let notice = audio::notify(self.state.language, None);
            self.pair_restore()
                .connection_notice
                .spawn(unless_shown(at, notice));
        }
    }

    fn connection_notice_due(&mut self, address: bluer::Address) -> bool {
        // Refreshing controls or retrying AACP keeps the same Bluetooth connection.
        let noticed = std::mem::replace(&mut self.pair_restore().noticed, true);
        if noticed || !self.state.popup {
            return false;
        }
        if self.last_notice.is_some_and(|(previous, time)| {
            previous == address && time.elapsed() < Duration::from_secs(30)
        }) {
            return false;
        }
        self.last_notice = Some((address, Instant::now()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        App, Model,
        lifecycle::{app, private_bus, ready_pair},
    };

    #[tokio::test]
    async fn only_a_bluetooth_connection_repeats_the_connected_notice() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        let address = bluer::Address([1; 6]);
        // Pretend that the notice for a quick reconnect no longer applies.
        let due = |app: &mut App<'_>| {
            app.last_notice = None;
            app.connection_notice_due(address)
        };
        assert!(due(&mut app));
        // Refresh controls and an AACP retry open another session on the same connection.
        app.reset("unavailable");
        app.use_pairs(Some(vec![pair.clone()]));
        assert!(!due(&mut app));

        let mut offline = pair.clone();
        offline.connected = false;
        app.use_pairs(Some(vec![offline]));
        app.use_pairs(Some(vec![pair]));
        assert!(due(&mut app));
    }

    #[tokio::test]
    async fn a_connection_is_announced_when_the_state_goes_out() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.pair_restore().unannounced = true;
        // Bluetooth can restart before the connection goes out.
        app.state.session.status = "radio";
        app.publish().unwrap();
        assert!(app.state.connected_at.is_none());
        app.state.session.status = "ready";
        // The saved settings are sent to the AirPods here.
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let before = crate::proximity::now_ms();
        app.publish().unwrap();
        let at = app.state.connected_at.unwrap();
        assert!(at >= before);
        let state: serde_json::Value = serde_json::from_str(&app.tx.borrow().json).unwrap();
        assert_eq!(state["connectedAt"], at);
        app.publish().unwrap();
        assert_eq!(app.state.connected_at, Some(at));

        // The next pair can have the notification off.
        app.state.connected_at = None;
        app.pair_restore().unannounced = true;
        app.state.popup = false;
        app.publish().unwrap();
        assert!(app.state.connected_at.is_none());
    }

    #[tokio::test]
    async fn unannounced_connection_does_not_leak_to_another_pair() -> anyhow::Result<()> {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        let model = Model::lookup("A3048").unwrap();
        let first = super::super::Pair::simulated(0, model);
        let second = super::super::Pair::simulated(1, model);
        let (addr_first, addr_second) = (bluer::Address([1; 6]), bluer::Address([2; 6]));
        app.state.pairs = vec![first.clone(), second.clone()];

        // Second pair connects, announces once, and settles.
        app.state.current = Some(second.id.clone());
        app.state.session.status = "ready";
        app.note_connection(addr_second);
        app.publish()?;
        assert!(app.state.connected_at.is_some());

        // First pair becomes ready and queues an announcement, then resets before publish.
        app.reset("unavailable");
        app.state.current = Some(first.id.clone());
        app.state.session.status = "ready";
        app.note_connection(addr_first);
        app.reset("unavailable");
        app.publish()?;
        assert!(app.state.connected_at.is_none());

        // Switching back to the already-noticed second pair must not trigger a new notice.
        app.state.current = Some(second.id.clone());
        app.state.session.status = "ready";
        app.note_connection(addr_second);
        app.publish()?;
        assert!(
            app.state.connected_at.is_none(),
            "stale announcement leaked onto already-noticed pair"
        );

        // Retrying AACP on the first pair still delivers its one-time notice.
        app.reset("unavailable");
        app.state.current = Some(first.id.clone());
        app.state.session.status = "ready";
        app.note_connection(addr_first);
        app.publish()?;
        assert!(app.state.connected_at.is_some());

        // A Bluetooth radio reset discards any unannounced notice.
        app.reset("unavailable");
        app.last_notice = None;
        app.pair_restore().noticed = false;
        app.note_connection(addr_first);
        app.reset("radio");
        app.state.pairs = vec![first.clone()];
        app.state.current = Some(first.id.clone());
        app.state.session.status = "ready";
        app.publish()?;
        assert!(app.state.connected_at.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn disabling_connection_notices_cancels_the_pending_notification() -> anyhow::Result<()> {
        use std::{fs, os::unix::fs::PermissionsExt, path::Path};

        let Some((bus, _session)) = super::super::isolated_bluez().await? else {
            return Ok(());
        };
        // The isolated service has only its temporary directory on PATH.
        fs::write("notify-send", "#!/bin/sh\necho sent >> notices\n")?;
        fs::set_permissions("notify-send", fs::Permissions::from_mode(0o700))?;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        app.state.demo = false;
        app.pair_restore().unannounced = true;
        app.publish()?;
        assert!(app.state.connected_at.is_some());

        tokio::time::sleep(super::CARD_WAIT / 2).await;
        app.preference("popup", 0)?;
        app.publish()?;
        tokio::time::sleep(super::CARD_WAIT).await;
        assert!(
            !Path::new("notices").exists(),
            "sent a disabled connection notice"
        );
        assert!(app.state.connected_at.is_none());
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_from_the_widget_replaces_the_notification() {
        for (answers, notified) in [
            (&[][..], true),
            (&[1], true),
            (&[2], false),
            (&[3], false),
            (&[1502], false),
            (&[1503], true),
            (&[9000], true),
            (&[2, 1], false),
            (&[3, 9000], false),
        ] {
            let sent = std::cell::Cell::new(false);
            let notice = super::unless_shown(2, async { sent.set(true) });
            let widget = async {
                tokio::time::sleep(super::CARD_WAIT / 2).await;
                assert!(!sent.get());
                for &at in answers {
                    super::connection_shown(at);
                }
            };
            tokio::join!(notice, widget);
            assert_eq!(sent.get(), notified, "{answers:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_card_covers_only_notices_already_waiting_in_its_window() {
        let notified = std::cell::Cell::new(false);
        let first = super::unless_shown(5000, async { panic!("duplicate for first") });
        let second = super::unless_shown(5005, async { panic!("duplicate for second") });
        super::connection_shown(5005);
        let later = super::unless_shown(5004, async { notified.set(true) });
        tokio::join!(first, second, later);
        assert!(
            notified.get(),
            "an old answer cannot suppress a new notification"
        );
    }
}
