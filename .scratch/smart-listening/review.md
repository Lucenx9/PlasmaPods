# Smart listening review

Base 19d6c05. The two static reviews cover 4d5737b. The resolutions below describe the subsequent changes.

## Standards

### Documented standards

- README.md, README.it.md and src/session.rs narrow “clears all readings” to “clears live readings.” GLOSSARY.md defines Session as clearing all AirPods readings on close. The new spec explicitly requests history and offline BLE readings. Resolve this documentation conflict by distinguishing live Session readings from opt-in history and nearby observations. The code still resets Session.
- Tickets 01–08 use resolved and claimed. The issue tracker directs ordinary issues to the five triage roles. Only Wayfinder documents these other statuses with a type, a map and an answer. Existing tickets also use resolved, so workflow intent is ambiguous.

### Fowler judgement calls

- **Duplicated code** — src/audio.rs and src/profiles.rs repeat application ID suffix removal, length and character checks. Share application ID parsing, keeping an empty rule as explicit removal.
- **Primitive obsession and repeated switches** — src/preferences.rs, src/session.rs, src/audio/playback.rs and Playback.qml encode conversation behavior with mode 2 and limit 100. A named policy and end event would clarify the sentinel values.
- **Shotgun surgery** — src/profiles.rs fixes the four slots while src/bin/plasmapods-cli.rs and Profiles.qml independently order Music, Work, Travel and Gaming. A reorder could silently target another profile.
- **Duplicated code** — NearbyLevels.qml and History.qml both implement proportional widths and the low battery color threshold. Share the bar.
- **Divergent change** — src/session.rs now owns history_command, edit_profile, demo_lid and conversation_event. Keep dispatch there and move feature-specific decisions into the existing modules.

## Spec

### Partial requirements

- Story 10, “isolated proof of concept for high quality simultaneous microphone and playback and KDE Connect handoff.” The lab checks synthetic silence and source registration without a consumer or concurrent stereo output. The bus test exercises local disconnect and reconnect. Neither demonstrates the interaction, even through simulation.
- Testing decisions, “Verify CodeScene and request independent Opus 5.5 High review.” Ticket 08 remains claimed with both checkboxes open. This commit contains no evidence of either review.

### Scope expansion

- Story 3, “pause on one removal, on last removal, or never.” Shared target selection also changes existing stem gestures. Next and Previous are suppressed when a single identifiable player has two streams or a notification overlaps. Previously one eligible playing MPRIS owner sufficed.

### Incorrect behavior

- Story 3, “resume only what we paused.” The resume check sees only the final state. A manual Play and Pause within 30 seconds can be undone by reinsertion or conversation end.
- Story 5, “timestamped last BLE battery values.” A cached closed lid could receive a fresh timestamp and trigger a false transition on the first live open report.
- Story 7, “preserve manual overrides.” A manual change before the first three-second application poll could be overwritten.
- Story 8, “with deletion.” Opt-out precedes file deletion. If deletion fails, the UI hides Clear history and re-enabling can reveal retained samples.
- Story 8, “conditional runtime estimate.” Expiry was checked only on publication. With no events a stale estimate could remain displayed.

## Independent review and resolutions

Opus 5.5 High reviewed tickets 01–06 statically at 4d5737b. The verdict was approval with reservations and no blocking finding. The reviewer did not run the suite or assess the separate laboratory experiment. No second Opus pass was requested.

- M1 and B4. The CLI can clear or disable history offline and erase all history even after unpairing. Erasure targets address-named JSON files. Retrying deletion remains possible after opt-out. Re-enabling clears a retained file before recording. A storage error is shown in History without repeated session errors. Live estimates continue independently and the next expiry wakes the session.
- M2. A first nearby detection still produces a standard notice. Cached data cannot populate timed offline readings. Only live readings count toward a lid transition. The private BlueZ test verifies the distinction.
- M3 and B5. Skip names whose owners disappear and verify the owner after a failed lookup. Allow a delayed pause confirmation for up to 500 ms. A playback-status subscription invalidates resume after a manual Play. Players that omit these signals may still hide interruptions. Stem presses again use a unique player, while automatic pause also requires a unique stream.
- M4 and B1. The rule trigger preserves changes over silence and ignores inconclusive observations. Manual commands can suppress an outstanding poll. The widget can explicitly assign the playing app. Both rule paths use the same application ID validation.
- B2 and B3. The conversation resume control displays the 30-second limit. Reconnect restoration independently skips unavailable controls. Explicit profile application still checks mode availability.
- The glossary and tracker document live versus retained observations and triage versus completion. A common bar draws nearby and history levels. Session listening orchestration moved into its own module. Numeric conversation settings and the public four-slot ordering remain compatibility constraints. Tests exercise both interfaces.
- The lab now verifies simultaneous synthetic input and stereo playback through four running PipeWire nodes. The package check exercises the two fixed remote command strings through a shell in a temporary home. Actual headset capture, compositor placement, the KDE Connect plugin and the phone end remain unverified.

**At review time** — Standards had seven findings, led by the session lifecycle terminology. Spec had eight findings, led by possible resume after a manual pause.
