# Splitting the session

At `e7d32e5` (1,302 lines), `src/session.rs` owns the session lifetime and also implements both adapters. Keep one owner of mutable state. Move inherent methods into private child modules, with no new types or forwarding methods.

## Ownership today

- `State` is the serialized snapshot. It carries the revision, demo flag, pairs and current ID, name, flattened Session and microphone, supported modes and cycle mask, saved controls, microphone choices, preferences, profiles, battery history, Nearby readings and key removals, and Output state. Serde skips the pending mode save, readback and ear deadlines, and HD playback state. Keep field order, renames, skips and flattening intact.
- `App` owns that state, the publication sender, request receiver and bus, preferences, history and proximity services, playback, conversation and per-address volume restores, preferred pair, profile trigger, reconnect restore tracking and last notification. `run` constructs it, chooses demo or live operation and handles signals and shutdown. `reset`, `pair` and `preference_key` manage shared lifetime and identity.
- `Startup` tracks subscription, deferred controls, restore eligibility and deadline, and replay for one link. `run_link` multiplexes frames, commands, timers, disconnection, microphone, catalog, application, proximity, history, battery and Output changes. Each continuing iteration refreshes microphone availability, restores HD, updates battery export and publishes in that order. `wait_until` also serves connection retries.
- The parent handles BlueZ discovery, pair selection, simulation, idle and connected commands, frame dispatch, Reading side effects, audio, preference changes and history consent. `App::publish` gathers proximity and history data. `State::publish` derives modes, serializes and advances the revision only for a JSON change. Private serials can change independently. `finish_request` publishes before replying.

The existing children already divide the work as follows.

| Module | Responsibility |
| --- | --- |
| `connection.rs` | Link retry and reconnect tracking, opening and closing a link, pair refresh, BlueZ changes, conversation worker lifetime and startup restore claims |
| `controls.rs` | Request classification, manual choice persistence, mode confirmation, edit expiry, readback, deferred replay and restore scheduling |
| `forget.rs` | Proximity opt-out, pair erasure, key removal retry and clearing live choices |
| `hd.rs` | Microphone side, HD requests, remembered opt-in and ear and transport readiness |
| `listening.rs` | Preset restore, explicit Apply, profile edits and application rules |

Keep Pending edit matching in `src/edits.rs` under [ADR 0002](../../docs/adr/0002-session-owns-pending-edits.md). The service's D-Bus interface stays in `src/ipc.rs`.

## One module per PR

Start with the large isolated adapter and leave the ordering-sensitive paths until last. Each list gives the methods to move. Use `pub(super)` for the named entry points, including calls from sibling tests. Keep all other moved methods private. Leave callers and test locations in place.

1. **`demo.rs`**. Expose `State::demo_audio`, `State::simulate` and `App::demo`. Keep `show_demo`, `demo_request` and `demo_lid` private. This removes two self-contained blocks without moving live I/O. Preserve synthetic frame order, pair reset and restore order, closed-reply checks and shared command completion.
2. **`hd.rs`**. Move `State::refresh_microphone` beside the existing HD methods and expose it to the loop and tests. Preserve the stereo, ready and model gates. Checking availability must never start capture.
3. **`output.rs`**. Expose `sync_audio`, `change_audio`, `restore_volume`, `conversation_event` and `wear_change`. This narrows the existing visibility of `restore_volume`. Preserve manual volume precedence, speech and wear handling, timeouts and the stereo result used by HD.
4. **`preferences.rs`**. Expose `apply_preferences`, `record_battery`, `history_command`, `check_proximity`, `preference`, `commit_preferences` and `save_preferences`. These methods coordinate pair settings and history consent with storage in the crate's existing modules. Preserve save-before-apply order, history rollback, demo isolation and the HD opt-out exception.
5. **`bluez.rs`**. Expose `live`, `retry_bluez` and `State::update_pairs`. Keep `monitor_bluez`, `without_bluez`, `watch`, `use_pairs` and `manage_link` private. Preserve owner-change cancellation, subscription lifetime, retry state, preferred pair selection and alias changes. Keep link opening in `connection.rs`.
6. **`readings.rs`**. Expose `handle_frame`. Keep `report`, `update_readings`, `on_ready` and `notify_once` private. Preserve proximity frame clearing, subscription timing, early returns, mode confirmation, wear and notification order, and replay after model discovery.
7. **`commands.rs`**. Expose `State::already_selected`, `check_target`, `idle`, `idle_request`, `request`, `finish_request`, `link_request`, `apply` and `control`. Keep `select` and `rename` private. Preserve target validation, idle versus connected dispatch, restore cancellation, write and confirmation order, and the published revision returned on success. Keep `apply` accessible to the profile tests.
8. **`publish.rs`**. Expose `App::publish` and keep `State::publish` private. Preserve the proximity wakeup order, both serialization passes, revision comparison and private serial updates. Check raw JSON and replies on a private demo bus.

Leave the three structs, `run`, shared lifetime and identity helpers, `wait_until`, `run_link` (64 lines), its `rules_enabled` and `waiting` guards, and the test modules in the parent. No unused functions or fields surfaced in the caller review. In particular, lifecycle and HD tests call `simulate` directly.
