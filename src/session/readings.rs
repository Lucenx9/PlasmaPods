use super::{App, Duration, Instant, Link, Startup, timeout};
use anyhow::Result;
use plasmapods::audio;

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
        self.report(link, data).await;
        if waiting_for_model && self.state.session.device.model.is_some() {
            self.replay_saved(Some(link), startup).await;
        } else if !startup.deferred.is_empty() {
            self.retry_deferred(startup, Some(link)).await;
        }
        self.finish_replay(startup);
        self.schedule_restore(startup);
        Ok(())
    }

    async fn report(&mut self, link: &Link, frame: &[u8]) {
        let device = &self.state.session.device;
        let address = link.device.address();
        let before = device.worn;
        if let Some(press) = device.press(frame) {
            let _ = timeout(
                Duration::from_secs(2),
                self.playback.skip(self.bus, address, press),
            )
            .await;
            return;
        }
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
        if let Some(level) = event.low_charge {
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
        if frame.starts_with(&[4, 0, 4, 0, 4, 0]) && self.record_battery().is_err() {
            self.state
                .session
                .report_error("Battery history unavailable");
        }
    }

    async fn on_ready(&mut self, link: &Link) {
        if self.state.proximity && link.send(crate::proximity::REQUEST).await.is_err() {
            self.state
                .session
                .report_error("Could not request proximity keys");
        }
        if self.state.popup {
            self.notify_once(link.device.address());
        }
    }

    fn notify_once(&mut self, address: bluer::Address) {
        if self.last_notice.is_some_and(|(previous, time)| {
            previous == address && time.elapsed() < Duration::from_secs(30)
        }) {
            return;
        }
        self.last_notice = Some((address, Instant::now()));
        tokio::spawn(audio::notify(self.state.language, None));
    }
}
