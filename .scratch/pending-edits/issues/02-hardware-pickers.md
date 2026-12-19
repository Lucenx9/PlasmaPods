# 02: Hardware pickers show Pending edits

**What to build:** The press, hold, calls, swipe interval, swipe, crown, one and personal pickers show what the session publishes. The widget keeps an optimistic draft only until the D-Bus reply and drops it on any error. Popup handling stays in the widget, and the picker's own logic for matching Readings to choices is deleted.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] A picker shows the published value and its "sent" or "unconfirmed" label, translated in English and Italian as today.
- [ ] The draft shows from the choice until the reply, then gives way to the published state. A busy service, invalid value, timeout, "Device changed" or rejection restores the previous value.
- [ ] The picker no longer reads saved controls to acknowledge a write. Saved labels and defaults behave as before.
- [ ] Isolated widget tests cover, for pickers, the draft until the reply, revert on error, a missing Reading, pair switching and reconnect. Their fixtures use the published Pending edits.
- [ ] Picker matching scenarios now covered by session tests are deleted, and the PR lists which tests moved. Any scenario the session tests lacked is added there first.
- [ ] The fixes for picker reversals, skipped sends and repeated Readings (PRs #224–#229) keep their behaviour, shown by session or widget tests.
- [ ] `./scripts/check` and `./scripts/agent verify` pass.
