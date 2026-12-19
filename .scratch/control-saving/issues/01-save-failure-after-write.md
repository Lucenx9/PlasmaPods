# A failed preference save reverts a control the AirPods already applied

Status: needs-triage

`Session::control` writes the AACP command and records it as sent before `remember_control` saves the explicit choice (`src/session/controls.rs:54-65`; `choose_microphone_side` in `src/session/hd.rs` follows the same order). If saving fails with "Device unavailable" or "Could not save settings", `SetFor` returns an error. The widget then drops its pending edit and shows the earlier value, even though the AirPods may already have applied the new one.

Found while mapping pending edits for ADR-0002. It is kept out of that refactor on purpose. This is inferred from the code and has not been reproduced. A regression would inject a save failure after the write and check that the published state keeps the pending edit while the reply reports the save error.
