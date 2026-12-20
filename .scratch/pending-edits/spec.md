# The session owns pending edits
Status: ready-for-agent

## Problem Statement
Base 5321361. After a control is changed in the widget, it can show the wrong value or the wrong status. This happens when a **Reading** arrives before the D-Bus reply, repeats the current value, answers an earlier choice after a quick reversal, or never arrives. It also happens when a command is rejected or when `Wait` skips the snapshot that showed the write.

The widget reconstructs each **Pending edit** from coalesced snapshots, in four separate copies: the hardware picker, the slider, the toggles and the press-and-hold cycle. The copies identify the answered write in four different ways and disagree in edge cases. The last ten fixes each patched only one copy, so the same class of bug keeps returning in the others.

## Solution
Follow ADR-0002. The Rust session is the only part that sees every write and every Reading in order. It decides which value to display and whether a Pending edit is still sent or has become unconfirmed, and it publishes both for each setting.

The widget shows what the session publishes. It keeps the optimistic choice until both the successful D-Bus reply and a snapshot at least as new as that reply, plus interface-only state: a slider drag, the cycle's unapplied draft and the picker popup.

This is a pure refactor. Today's tests define the behaviour. The few places where the copies disagree are settled below.

## User Stories
1. As a listener, I want my new choice shown immediately after I pick it, so that the widget feels responsive.
2. As a listener, I want the widget to show "sent" while the AirPods have not confirmed my choice, so that I know it is not applied yet.
3. As a listener, I want a matching Reading to clear "sent" at once, so that a confirmed choice looks confirmed.
4. As a listener, I want a Reading that arrives before the D-Bus reply to count, so that a fast device is not shown as pending.
5. As a listener, I want a Reading that repeats the current value to confirm my choice at once, so that I do not wait four seconds for nothing.
6. As a listener, I want a Reading that `Wait` skipped in the widget to still confirm my choice, so that coalesced snapshots never leave a stale "sent".
7. As a listener, I want a quick reversal (A → B → A) to end on A even when the AirPods answer B late, so that a late Reading does not undo my last choice.
8. As a listener, I want a late Reading for an earlier choice to leave my later choice pending, so that the widget does not claim the later choice failed.
9. As a listener, I want a Reading that matches none of my writes to replace them, so that a rejection or a rounded value shows what the AirPods actually use.
10. As a listener, I want "unconfirmed" when no Reading arrives within four seconds, while my explicit choice stays shown, so that a missing measurement is not mistaken for a rejection or a confirmation.
11. As a listener, I want a Reading after the deadline to replace an unconfirmed choice, so that the widget catches up with the device.
12. As a listener, I want a rejected command to restore the value shown before it, so that the widget never shows a choice the service refused.
13. As a listener, I want a rejected later choice to leave an earlier accepted one pending, so that one failure does not erase the other.
14. As a listener, I want to be able to retry the press-and-hold cycle after a rejection without re-entering it, so that Apply stays useful.
15. As a listener, I want switching pairs to drop the previous pair's pending edits, so that one pair's state never shows on another.
16. As a listener, I want a reconnect or session reset to drop pending edits and show replayed choices as sent, then as unconfirmed if no Reading arrives, so that restored choices are honest.
17. As a listener, I want the listening mode to keep its current error messages for a different or missing confirmation, so that mode feedback does not regress.
18. As a listener, I want my saved choices restored per pair as today, so that this refactor never changes what is remembered.
19. As a listener, I want a preset-covered setting such as the adaptive level to confirm through Readings alone, so that a pinned preset does not hide confirmation.
20. As an Italian-speaking listener, I want every status word still translated, so that nothing new appears in English.
21. As a screen-reader user, I want the control values and states exposed exactly as before, so that accessibility does not regress.
22. As a contributor, I want one place that decides Pending edit outcomes, so that a fix applies to every control.
23. As a contributor, I want every pending-edit scenario testable with AACP byte frames and no bus, so that regressions are cheap to reproduce.
24. As a contributor, I want widget tests to cover only display, the draft and the required lifecycle cases, so that scenarios are not duplicated per widget.
25. As a maintainer, I want each control family migrated in its own PR, so that reviews stay small and every step is shippable.

## Implementation Decisions
- **Scope.** AACP-confirmed controls:
  - the hardware pickers (press, hold, calls, swipe interval, swipe, crown, one, personal);
  - the level and chime sliders;
  - the conversation, allowOff, optimized and microphone toggles;
  - the press-and-hold cycle;
  - the listening mode.

  The **Output** volume and mute use only the widget draft (see Further Notes). Stem and service preferences are excluded, because their Reading is final when the reply arrives.
- **Owner.** The control `Session` state machine owns Pending edits. It already receives writes, AACP frames and expiry, and it serialises the state the widget receives through `Wait`. Its interface stays small: record a write for a setting, receive a frame, expire overdue edits, and the published state.
- **One matching rule.** For each setting, the session keeps the ordered list of writes not yet answered.
  - A Reading equal to the latest write confirms all writes.
  - A Reading equal to an earlier write answers that write and the ones before it. Later writes stay pending.
  - A Reading equal to none answers all writes and is displayed.
  - A Reading that repeats the displayed value counts like any other Reading.

  For ambiguous Allow Off reversals, only the oldest active write retires. A matching latest Reading settles the toggle immediately. Access to Off still waits for a positive Reading after all possible earlier replies, as described in [ADR-0002](../../docs/adr/0002-session-owns-pending-edits.md#allow-off-reversals).
- **Deadline.** Every Pending edit expires four seconds after its write. The session's caller keeps the timer, as it does for the mode today. On expiry the state becomes unconfirmed and the displayed value stays the explicit choice until a Reading arrives. The mode keeps its current error text. The deadline now starts at the write instead of the reply. The difference is negligible, because the session publishes before it replies.
- **Published shape.** For each setting with a Pending edit, the session publishes its value and its state (sent or unconfirmed). It replaces the stored `sent` map and mode `pending`. Both JSON fields remain for older widgets (see Further Notes). With no entry, the widget shows the Reading, then the saved choice, then the widget default, as today. `savedControls` stays only for saved labels, defaults and replay, and is no longer read as an acknowledgement. Field names are chosen in the first ticket and kept consistent afterwards.
- **Rust readers of `sent`.** Readers follow Pending edits. [ADR-0002](../../docs/adr/0002-session-owns-pending-edits.md#readers-after-an-earlier-reading) records the intentional changes for level, one-AirPod ANC and press speed. Conversation reversals keep their write order across expiry so a delayed On cannot override an outstanding Off.
- **Resets.** A session reset (pair switch, link start, end or failure, disconnect) clears every Pending edit, as it clears `sent` today. Replay records its writes as Pending edits.
- **Widget.** A control shows the optimistic choice until the D-Bus reply succeeds and the widget sees a snapshot whose `revision` is at least the revision in that reply. Either can arrive first because `Wait` and `SetFor` are independent calls. Until then, a successful reply keeps the choice marked as sent. The bridge keeps one `Wait` in flight and ignores a reply from an owner that has left the bus. A lower or newly absent revision starts a new service sequence and clears outstanding choices. On any error (busy, invalid value, timeout, "Device changed", rejection) it drops the choice immediately. Interface-only state stays in QML: slider drag and held-key repeat, the cycle draft, revision and Apply (kept after a rejection, as today), and the picker popup handling. The shared readback timers and the per-widget matching logic are deleted. Wrappers with nothing left to hold are deleted too, if the deletion test confirms they are shallow.
- **Words stay in the widget.** The session publishes states, not words. "Sent", "unconfirmed", "saved", "default" and "widget default" stay translated in the widget. Any new D-Bus error string gets an Italian entry.
- **Migration order.** Use expand, migrate, contract, with one PR per step. First the session publishes Pending edits next to the old `sent` field. Then come the hardware pickers, sliders, toggles, cycle and listening mode, in parallel once the first step lands. Ticket 07 removes the duplicate Rust state and retains output-only compatibility fields. The Output reassessment follows the sliders. Tickets live in `issues/`.

## Testing Decisions
- **What a good test is.** Assert only observable behaviour through the interface: the sequence of writes, frames and expiries in, the published value and state per setting out. Never assert internal lists or counters.
- **Session tests.** They cover every scenario: Reading before reply, repeated Reading, skipped snapshot, reversal with late, out-of-order or repeated Readings, rejection, a Reading matching no write, expiry and a later Reading, reset and replay, preset-covered level, and allowOff and conversation. They use AACP byte frames and no bus or Bluetooth.

  Prior art: the mode test in the session lifecycle suite, and the device control and protocol tests.
- **App-level tests.** Existing session lifecycle tests on a private bus keep covering replay, saving and restore. Extend them only where the new state changes their assertions.
- **Widget tests.** Use real pages against a bridge whose call and watch are replaced, like the hardware reports suite. For each migrated family, cover both orders of the successful reply and its snapshot, revert on error, missing Reading, pair switching and reconnect, in English and Italian where text is checked. Fixtures switch to the new published state. Per-widget matching scenarios now covered by session tests are deleted in the same PR, and the PR lists which tests moved.
- **Device writes.** The demo adapter confirms every write at once, so pending-edit tests never rely on demo writes. Never write to real headphones.
- **Gates.** `./scripts/check`, the CodeScene pre-commit safeguard on staged Rust, and `./scripts/agent verify` after each commit.

## Out of Scope
- A preference save that fails after the write reverts a control the AirPods applied. This is tracked in `.scratch/control-saving/issues/01-save-failure-after-write.md`.
- Stem, service preferences, language and other local pickers.
- Any change to what is remembered per pair, profiles, presets or restore rules.
- Changing the four-second readback window or the mode error texts.
- Visual changes to controls or status labels.

## Further Notes
- Decision record: `docs/adr/0002-session-owns-pending-edits.md`. Vocabulary: **Reading** and **Pending edit** in `GLOSSARY.md`.
- Where the old copies disagreed, the spec settles it as follows:
  - **Repeated or skipped Reading:** it confirms at once, as the picker does today.
  - **Reading that matches none of the writes:** all writes end.
  - **Write accepted but not yet answered:** it stays pending until a Reading answers it.
  - **Cycle after a rejection:** its draft is kept.
- **Output (ticket 08).** Volume and mute need no Pending edit. After the mixer write, `App::change_audio` awaits `Sink::monitored` and records its Reading or marks the Output unavailable. `finish_request` publishes that state before replying to `Set` or `SetFor`. Later monitor updates can change the Reading. The isolated mixer fixture checks volume, mute and unmute on the next query. It does not measure real hardware timing.
- The widget keeps the Output draft until both the reply and a `Wait` snapshot at or beyond its revision, in either order. The published Reading wins even if rounded or unchanged. A rejected follow-up reveals the previous draft or latest Reading. Output loss, a pair change, reconnect or service restart drops outstanding drafts. With an older service (`"ok"`, no revision), the draft ends at the reply and the most recent snapshot supplies the Reading. No timeout or missing Reading sends a command.
- Published shape (ticket 01): `device.pendingEdits` maps a setting to `{"value": u8, "state": "sent" | "unconfirmed"}`. Settings without a Pending edit have no entry. The session's pending-edit module documents it.
- Ticket 02 adds a top-level `revision` (u64) that increases whenever the published JSON changes, including across pair changes and reconnects. Identical publications keep the same revision. Successful `Set` and `SetFor` calls return the revision at publication as a decimal string. A new service process starts a new sequence.
- **Older services.** The [widget and service update separately](../../docs/packaging.md#kde-store-widget). Without `revision`, speech and language pickers keep choices awaiting replies when a snapshot contains an unrelated value. A successful `"ok"` reply starts the existing four-second wait for the preference update. If all outstanding calls fail, the picker shows the latest snapshot.
- **Older hardware controls.** Without `revision`, hardware pickers keep the optimistic choice until the reply. If the service omits `device.pendingEdits`, they display the value in `device.sent` ahead of the Reading, saved choice or default. The label changes from sent to unconfirmed after four seconds. The choice remains visible until the service clears it, so the next edit starts from that value. Expiry never sends a command. A present `device.pendingEdits` map takes precedence even when empty.
- **Version skew (ticket 07).** [Beta 5](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.5) would enable mode buttons and could show a stale confirmed picker without the legacy fields. Publish `pending` only as the sent mode or null and `device.sent` as the non-mode choices awaiting Readings, including expired choices and the Allow Off access guard. Remove both projections once all supported widgets use `pendingEdits` for every control including mode. Current widgets still accept `"ok"` without a revision and use top-level `pending` when the mode entry is absent.
