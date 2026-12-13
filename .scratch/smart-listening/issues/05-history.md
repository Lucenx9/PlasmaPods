# Battery history

Status: resolved

Blocked by: 01

Show an opt-in per-device history, consumption and estimates and support erasure.

- [x] Verify the behavior with isolated checks or documented evidence.
- [x] Record findings and limits.

## Comments

A pair must opt in. Each file holds at most 48 timestamped session snapshots, sampled at most once every 3 minutes from live AACP readings, including the last known level for each component. The service uses $XDG_STATE_HOME/plasmapods/history or ~/.local/state/plasmapods/history. The directory is created with mode 0700 and each address-named file with mode 0600. Demo data stays in memory. Clearing keeps consent, disabling deletes the history. The CLI can erase all history even if BlueZ is down. Tests verify address-named files are removed while unrelated files stay in place.

The hourly rate and remaining minutes use only fresh reports for that component in the current session. At least three samples spanning 15 minutes and a fall of three percentage points are required. The window covers up to an hour and resets on charging, an optimized hold, an unavailable reading, an increase, a gap longer than 15 minutes or a disconnect. The estimate assumes continued use at the observed rate.

Rust fixtures checked separate estimates, missing components, holds and expiry. The isolated demo and Qt Quick checks passed in English and Italian for consent, pair switching, clear, disabled reporting and narrow layouts. A separate fixture replay with a temporary state directory verified file modes, throttling, reload, isolation and deletion. No physical device or long-duration discharge test was run.
