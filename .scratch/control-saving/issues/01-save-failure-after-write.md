# A failed preference save reverts a control the AirPods already applied

Status: resolved

`Session::control` writes the AACP command and records it as sent before `remember_control` saves the explicit choice (`src/session/controls.rs:54-65`; `choose_microphone_side` in `src/session/hd.rs` follows the same order). If saving fails with "Device unavailable" or "Could not save settings", `SetFor` returns an error. The widget then drops its pending edit and shows the earlier value, even though the AirPods may already have applied the new one.

Found while mapping pending edits for ADR-0002. It is kept out of that refactor on purpose. This is inferred from the code and has not been reproduced. A regression would inject a save failure after the write and check that the published state keeps the pending edit while the reply reports the save error.

## Comments

Reproduced on 2073754 with a simulated pair, private bus, byte fixtures and an unwritable preferences directory. For Personalized Volume and microphone side, revision 2 kept the Pending edit at zero with the earlier Reading of 1. The error reply made the widget show 1 again until Wait delivered revision 2. A demo echo confirmed the choice immediately and still returned the save error. No hardware was tested.

After a successful write, the session now returns the published revision and puts the save failure in the panel's translated error label. A matching Reading clears the edit while the warning survives the notification refresh. The session lifecycle tests and the English and Italian SettingsToggles tests cover the failure and the interval before Wait catches up.

Review reproduced two ways to lose the warning before Wait delivered it. Restoring the current mode erased an unsaved microphone warning, and choosing an already saved level erased an unsaved Personalized Volume warning. Returning to the saved microphone side also left its own warning visible. The session now keeps failures by setting until that choice is saved, replaced with the saved value or cleared by a session reset.

The recovery test also reopens the preferences file. A successful Pause change writes the last committed controls, so an earlier failed choice remains unsaved. A later commit that includes the failed value clears its warning without resending the command. The widget tests now cover the alert label, later revisions, pair changes and reconnects.

Two more isolated regressions reproduced on a6fdbec. Returning to the saved microphone side hid a failed save for a confirmed listening mode. A successful Forget pair left a save warning in the live session. Manual mode changes still wait for a matching Reading before saving, and now use the same warning tracking as other controls. Forget clears those warnings only after removing the current pair's preferences.
