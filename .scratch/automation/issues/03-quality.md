# Widget visual regression, suspend/resume, translation, malformed parser and resource tests.

Status: resolved

Blocked by: None

## Comments

Approved test boundaries from the spec
- Byte fixtures exercise malformed AACP reports and preserve prior readings on rejection. No radio or socket.
- Private D-Bus tests exercise repeated login1 suspend and resume signals, BLE monitoring and opt-out. No actual sleep.
- Software-rendered Qt Quick images check visible battery gauges in English and Italian. Font and theme differences are expected.
- The widget catalog checks QML translation coverage. It cannot judge translation quality.
- The isolated demo process checks idle CPU and memory on Linux. It excludes Bluetooth, the desktop and long-term profiling.

Verified on Debian 13 with Qt 6.8.2 and the debug demo.

- `LANGUAGE=en bash tests/qml.sh` and `LANGUAGE=it bash tests/qml.sh` each passed 54 cases. The new check samples 25%, 50% and 75% arcs and label repainting on the same panel at a fixed scale. A temporary fixture with a hidden gauge failed. Waiting for the audio page to render fixed a premature click.
- `python3 tests/translations.py` covered 199 entries. Temporary missing, empty and duplicate strings failed. The scan covers quoted QML keys, capitalized menu literals, known lowercase labels and a list of D-Bus messages. New indirect lowercase labels and service messages require updating those lists.
- `cargo test --locked --test protocol` passed 14 cases including full-byte mutations and every truncated prefix of three reports. `cargo clippy --locked --test protocol -- -D warnings` passed.
- `/usr/bin/python3 -B tests/proximity.py` passed ten consecutive runs. Two mock login1 cycles per run check monitor cleanup, fresh BLE readings and suppression of duplicate connections and notifications.
- `python3 tests/resources.py` measured a two-second idle window with no recorded CPU ticks and a 12.7 MiB high-water mark. Smoke limits are 25% of one core and 128 MiB peak RSS. An intentionally lowered 1 MiB cap failed.
