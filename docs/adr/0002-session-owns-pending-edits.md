# The session owns pending edits

A **Pending edit** ends when a **Reading** settles it, when the command is rejected, when the session resets or, for the listening mode, when a newer choice replaces it. When the wait for a reading runs out, it stays pending as unconfirmed. Only the Rust session sees every write and every reading in order. The widget receives coalesced snapshots through `Wait`, which can skip the snapshot that showed a write. The widget used to reconstruct pending edits from those snapshots in four separate copies, in the picker, the slider, the toggles and the press-and-hold cycle. Each copy drifted from the others, and fixes kept landing in only one of them. The session therefore decides which value to display and whether it is sent or unconfirmed, and publishes both.

A successful D-Bus reply carries the published revision. The widget keeps the optimistic choice until it has both the reply and a snapshot at least that new. A rejection, pair change or service restart clears the choice. Slider drags and unapplied cycle edits stay in the widget.

## Exceptions to the matching rule

### Conversation reversals

An outstanding or reported Off blocks speech handling. The session keeps the order of unanswered Conversation Awareness writes through expiry. After On → Off, a late On can still answer the earlier write. Off remains unconfirmed and preset capture skips the setting. After Off → On, an earlier Off keeps speech blocked and capture skips the pending On. A matching On then enables speech. This is a conservative policy inferred from the [control format in LibrePods 89356c0](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/control_commands.md#L152-L154) and [podsd 9a33ce4](https://github.com/madeitdisfar/podsd/blob/9a33ce47cd304a19cfc049ed5582acd06ed4d070/src/settings.rs#L493-L497). Neither establishes reply ordering.

### Allow Off reversals

[Apple’s AirPods guide](https://support.apple.com/guide/airpods/dev9812f5cc3/web) requires an opt-in before Off is available on AirPods Pro 2 and 3. [LibrePods at 89356c0](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/control_commands.md#L3-L15) shows no request ID in the [0x34 control](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/control_commands.md#L184-L186). [podsd at 9a33ce4](https://github.com/madeitdisfar/podsd/blob/9a33ce47cd304a19cfc049ed5582acd06ed4d070/src/settings.rs#L8-L21) reports missing confirmations and no Allow Off Reading on some AirPods Pro 3. No source establishes one Reading per write.

When an Allow Off Reading matches an earlier outstanding choice and differs from the latest, the session retires only the oldest write. This is a defensive inference. After Disable → Enable → Disable, an enabled Reading could be a rejection of the first Disable or confirmation of Enable. A Reading matching the latest choice still confirms it immediately, including retries. A Reading matching no outstanding choice replaces the Pending edit.

The toggle displays that result. The service separately decides when Off is available for direct selection and the press-and-hold cycle. An earlier positive Reading during a burst must not unlock Off.

The write list keeps one place per possible Allow Off reply. Each valid Reading retires one place for access, even if the toggle has already settled or expired. Places left over after confirmation cannot match a new edit. The service omits settled edits from `pendingEdits` and keeps Off out of both `modes` and `cycle_mask` until the list is empty and the Reading is positive.

## Readers after an earlier Reading

Readers follow the same matching rule. The old `sent` map dropped these settings on the first valid Reading. The following differences are intentional.

- After level 49 → 0 and a Reading of 49, preset capture omits level. The zero remains pending.
- Only an explicit Apply can override a pending non-mode choice. For each non-mode setting with a Reading, Apply writes the profile value if either the Reading or the Pending edit differs from it. Choosing 49 again must counter a pending zero that could still take effect.
- A pinned preset restores its supported non-mode settings once per Bluetooth connection, as soon as the model is known and even without a Reading. Only its mode waits until the AirPods can use it, and restoring it leaves non-mode edits alone.
- An app rule also skips sent and unconfirmed non-mode edits. It requires a Reading for each setting it changes. Switching apps can therefore change Personalized Volume while a manual level stays pending. All three paths leave saved manual choices intact.
- With one AirPod worn, after `one` 1 → 0 and a Reading of 1, only Transparency is available. The earlier enable cannot unlock Noise Cancellation or Adaptive. Keep the unanswered writes through expiry, as for Conversation Awareness. This is a conservative matching rule for ambiguous Readings, tested with synthetic frames.
- After press speed 2 → 0 and a Reading of 2, the compatibility map keeps `press: 0`. Beta 5 displays the pending choice and leaves the confirmed index unset. Updating the hint sends no command and leaves the mode guard unchanged.

## Independently updated widgets and services

[The service updates separately](../packaging.md#kde-store-widget). In [Beta 5](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.5), [mode buttons](https://github.com/Lucenx9/PlasmaPods/blob/v0.1.0-beta.5/plasmoid/contents/ui/Listening.qml#L58) become available without `pending`. [Hardware pickers](https://github.com/Lucenx9/PlasmaPods/blob/v0.1.0-beta.5/plasmoid/contents/ui/Hardware.qml#L232-L234) can treat the previous Reading as confirmed without `device.sent`.

The session derives both fields from Pending edits at serialization only. Top-level `pending` is the mode while sent and null otherwise. `device.sent` carries non-mode choices awaiting Readings, including after expiry. Both `pendingEdits` and `device.sent` omit a settled Allow Off edit even while access to Off is still gated. Remove both projections once every supported widget uses `pendingEdits` for all controls, including mode.

In the other direction the widget accepts `"ok"` without a revision. It uses `device.sent` if `pendingEdits` is absent. Both the widget and the CLI use top-level `pending` if the mode entry is absent.

## Considered Options

- **One shared QML module.** It would remove the duplication but still guess the order of events from skipped snapshots. Rejected.

## Consequences

- Rust readers use Pending edits directly. `savedControls` is no longer used to acknowledge writes.
- The demo adapter confirms every write immediately, so tests of pending-edit rules inject AACP frames.
