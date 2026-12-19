# The session owns pending edits

A **Pending edit** ends when a **Reading** confirms it, when the command is rejected, or when the wait for a reading runs out. Only the Rust session sees every write and every reading in order. The widget receives coalesced snapshots through `Wait`, which can skip the snapshot that showed a write. The widget used to reconstruct pending edits from those snapshots in four separate copies, in the picker, the slider, the toggles and the press-and-hold cycle. Each copy drifted from the others, and fixes kept landing in only one of them. The session therefore decides which value to display and whether it is sent or unconfirmed, and publishes both.

A successful D-Bus reply carries the published revision. The widget keeps the optimistic choice until it has both the reply and a snapshot at least that new. A rejection, pair change or service restart clears the choice. Slider drags and unapplied cycle edits stay in the widget.

## Considered Options

- **One shared QML module.** It would remove the duplication but still guess the order of events from skipped snapshots. Rejected.

## Consequences

- `device.sent` and the top-level mode `pending` give way to a published pending edit per setting. `savedControls` is no longer used to acknowledge writes.
- The demo adapter confirms every write immediately, so tests of pending-edit rules inject AACP frames.
