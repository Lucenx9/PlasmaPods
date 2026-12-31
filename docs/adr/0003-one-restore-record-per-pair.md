# One restore record per pair

After a Bluetooth reconnect the session restores the saved listening mode and controls, once. The Bluetooth connection outlives the AACP sockets it carries, so a retried AACP session must send only what is still missing and leave later changes alone.

That progress used to be split between maps kept for the Bluetooth connection and a working copy kept for each AACP session. Every step that sent, cancelled or replaced a choice had to copy one into the other. A forgotten copy brought back a setting that a profile had just replaced ([#304](https://github.com/Lucenx9/PlasmaPods/pull/304), [#306](https://github.com/Lucenx9/PlasmaPods/pull/306)).

`Restore` now keeps one `PairRestore` for each connected pair. It is the only place that says what is left to restore, and it goes away when the pair disconnects or reconnects.

- **`waiting`** holds the saved controls that failed to send or that the AirPods could not take yet. A control leaves it when any write for that control goes out. It also leaves when an applied profile matches its Reading, when the saved choice changes or when the pair is forgotten.
- **`failed`** names the controls in `waiting` that failed to send. Their warning stays while they wait, even if a permission goes away or the AACP session is retried. A control that never failed waits without a warning.
- **`microphone_done`** covers the saved microphone side. A failed side waits for the next AACP session and keeps its warning until then. A matching Reading or a new choice ends that retry.
- **`mode_done`** covers the saved mode. The mode waits for its Reading and permissions and for a short settling interval, so it is not in `waiting`. It is done once the write goes out, the Reading already matches or an explicit choice replaces it. A failed write leaves it due, and `mode_unsent` keeps its warning until it is done.
- **`save_pending_mode`** is a mode the user chose that is saved only when a Reading confirms it. It says nothing about what to restore, but it lasts as long. A Reading from a new AACP session on the same Bluetooth connection can still confirm the choice.
- **`keys_failed`** says that the last request for proximity keys did not go out. It restores nothing either, but the next AACP session asks again, so its warning lasts across the retry.
- **`audio_done`** records that the service asked BlueZ to connect missing profiles or the user asked to disconnect. Even a failed request prevents another attempt on this Bluetooth connection. The check for a missing audio card belongs to the live Session.
- **`permissions`** holds the latest known values of Allow Off and Noise Cancellation with One AirPod from earlier AACP sessions on this connection. Some AirPods never report them, so the next session keeps each value without a write until a Reading arrives.
- **`trigger`** follows the playing application: its rule and the manual choice that overrides it. **`alerts`** holds the low battery notices already shown. Neither is a restore, but both end with the connection at the latest. They used to belong to the active pair and were copied in and out of the record at every switch.

`Startup` keeps only what ends with the AACP session: its timers, the subscription and the HD microphone restore.

## Kept separate

- A **Pending edit** starts when a write goes out, which is where a restore ends ([ADR-0002](0002-session-owns-pending-edits.md)).
- `Trigger.blocked` is an app rule waiting for its mode. It shares the record, but it is never due: it can be retried several times on one connection, and only while its application plays.

## Consequences

- The warnings about a restore are read from this record each time the state is published. Nothing raises or clears one by hand, so a new path cannot forget to. They show only while the pair is in use, because a pair the user has just left stays current until the next catalog read.
- An unidentified model supports no controls. Nothing may read `waiting` as unsupported before the model is known, or the choices would be dropped.
- Retrying the microphone side leaves later profile changes and session-only stem consent intact.
