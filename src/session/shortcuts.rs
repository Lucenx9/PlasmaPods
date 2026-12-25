use super::App;
use crate::ipc::Request;
use std::collections::HashMap;
use tokio::time::{Duration, Instant};

// Apple's default press-and-hold cycle: Noise Cancellation and Transparency.
const DEFAULT_CYCLE: u8 = 6;

/// The last use of each global shortcut. Before Plasma 6.5 a held key runs its shortcut again, first after
/// 600 ms by default and then many times a second.
#[derive(Default)]
pub struct LastShortcut(HashMap<String, (Option<String>, Instant)>);

impl LastShortcut {
    pub fn repeats(&mut self, key: &str, pair: Option<&str>, now: Instant) -> bool {
        // Each mode is confirmed before the next, so quick presses can stay close together.
        let quiet = match key {
            "nextMode" => 250,
            "toggleConversation" | "disconnect" => 1000,
            _ => return false,
        };
        let last = self.0.insert(key.into(), (pair.map(Into::into), now));
        last.is_some_and(|(target, at)| {
            // Disconnecting selects the next connected pair, which the held key must not reach.
            (key == "disconnect" || target.as_deref() == pair)
                && now - at < Duration::from_millis(quiet)
        })
    }
}

impl App<'_> {
    /// Replaces a relative shortcut with the choice it stands for. Without one, the request
    /// keeps its name and is rejected like any unknown command.
    pub(super) fn resolve_shortcut(&self, req: &mut Request) {
        let (key, value) = match req.key.as_str() {
            "nextMode" => {
                let cycle = self.shown("cycle").unwrap_or(DEFAULT_CYCLE);
                ("mode", self.state.session.device.next_mode(cycle))
            }
            "toggleConversation" => {
                let on = self.shown("conversation") == Some(1);
                ("conversation", Some(u8::from(!on)))
            }
            _ => return,
        };
        if let Some(value) = value {
            req.key = format!("remember.{key}");
            req.value = value;
        }
    }

    /// The value the widget shows, unless it falls back to a default.
    fn shown(&self, key: &str) -> Option<u8> {
        let device = &self.state.session.device;
        device
            .pending_edits
            .control(key)
            .or_else(|| device.settings.get(key).copied())
            .or_else(|| self.state.saved_controls.get(key).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        App, Model, Startup,
        lifecycle::{app, private_bus, ready_pair, request},
    };
    use super::{Duration, Instant, LastShortcut};

    #[test]
    fn a_held_shortcut_runs_once() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        for key in ["toggleConversation", "disconnect"] {
            let mut last = LastShortcut::default();
            assert!(!last.repeats(key, Some("a"), start));
            for ms in (600..3000).step_by(40) {
                assert!(
                    last.repeats(key, Some("a"), after(ms)),
                    "{key} after {ms} ms"
                );
            }
            assert!(
                !last.repeats(key, Some("a"), after(4000)),
                "{key} pressed again"
            );
            // Only a disconnect changes the pair by itself.
            let next = last.repeats(key, Some("b"), after(4600));
            assert_eq!(next, key == "disconnect", "{key}");
            assert!(!last.repeats("nextMode", Some("b"), after(4610)));
            assert!(!last.repeats("nextMode", Some("b"), after(4900)));
            assert!(last.repeats("nextMode", Some("b"), after(4940)));
            assert!(!last.repeats("mode", Some("b"), after(4950)));
            // Another shortcut in between must not end the wait.
            assert!(last.repeats(key, Some("b"), after(5000)), "{key}");
        }
    }

    /// Runs the shortcut, then reads the setting.
    async fn press(app: &mut App<'_>, shortcut: &str, setting: &str) -> Option<u8> {
        let (mut req, _reply) = request(shortcut, 1);
        req.target = app.state.current.clone();
        let startup = &mut Startup::default();
        app.request(req, None, startup).await.unwrap();
        app.state.session.device.settings.get(setting).copied()
    }

    async fn modes(app: &mut App<'_>, presses: usize) -> Vec<Option<u8>> {
        let mut seen = Vec::new();
        for _ in 0..presses {
            seen.push(press(app, "nextMode", "mode").await);
        }
        seen
    }

    #[tokio::test]
    async fn next_mode_follows_the_press_and_hold_cycle() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        // Without a Reading no mode comes next.
        assert_eq!(press(&mut app, "nextMode", "mode").await, None);
        let settings = &mut app.state.session.device.settings;
        settings.extend([("mode", 1), ("allowOff", 1)]);
        // Apple's default cycle applies until the AirPods report theirs.
        assert_eq!(modes(&mut app, 3).await, [Some(3), Some(2), Some(3)]);
        let saved = app.prefs.controls(Some(&pair.preference_key()));
        assert_eq!(saved.get("mode"), Some(&3), "the choice was not remembered");
        app.state.session.device.settings.insert("cycle", 15);
        let all = [Some(4), Some(2), Some(1), Some(3)];
        assert_eq!(modes(&mut app, 4).await, all);
        // Off leaves the cycle until the AirPods allow it again.
        app.state.session.device.settings.insert("allowOff", 0);
        assert_eq!(modes(&mut app, 3).await, [Some(4), Some(2), Some(3)]);
        // With one AirPod in ear only Transparency is left.
        app.state.session.device.worn = Some(1);
        assert_eq!(modes(&mut app, 1).await, [Some(3)]);
    }

    #[tokio::test]
    async fn next_mode_continues_from_the_choice_on_screen() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        ready_pair(&mut app, Model::lookup("A3048").unwrap());
        let session = &mut app.state.session;
        session.device.settings.extend([("mode", 3), ("cycle", 14)]);
        session.sent("mode", 4);
        // A mode still on its way is not overtaken.
        assert_eq!(press(&mut app, "nextMode", "mode").await, Some(3));
        let session = &mut app.state.session;
        session.expire_edits(session.edit_deadline().unwrap());
        assert_eq!(press(&mut app, "nextMode", "mode").await, Some(2));
    }

    #[tokio::test]
    async fn conversation_awareness_toggles_from_the_choice_on_screen() {
        let (_daemon, bus) = private_bus().await;
        let mut app = app(&bus);
        let pair = ready_pair(&mut app, Model::lookup("A3048").unwrap());
        let toggle = "toggleConversation";
        assert_eq!(press(&mut app, toggle, "conversation").await, Some(1));
        assert_eq!(press(&mut app, toggle, "conversation").await, Some(0));
        let saved = app.prefs.controls(Some(&pair.preference_key()));
        assert_eq!(saved.get("conversation"), Some(&0));
        // Many AirPods never confirm a change, so the sent choice is what the switch shows.
        app.state.session.sent("conversation", 1);
        assert_eq!(press(&mut app, toggle, "conversation").await, Some(0));
        ready_pair(&mut app, Model::lookup("A2096").unwrap());
        assert_eq!(press(&mut app, toggle, "conversation").await, None);
    }
}
