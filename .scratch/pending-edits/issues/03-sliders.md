# 03: Level and chime sliders show Pending edits

**What to build:** The adaptive level and chime sliders show what the session publishes. Dragging, held-key repeat and accessibility value writes stay in the widget. The slider's own request list and readback timer go away for these settings. The volume slider shares the same control and keeps its current behaviour until ticket 08.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] Level and chime show the published value and state. A drag is never overwritten by a Reading while the handle is held.
- [ ] The draft lasts until the reply and is dropped on error, which restores the previous value. A rounded Reading from the device replaces the choice.
- [ ] Level confirms through Readings while a preset covering it is pinned. This case had no test before, so one is added.
- [ ] Volume behaves exactly as before. Its existing tests pass unchanged.
- [ ] Isolated widget tests cover the draft, revert on error, a missing Reading, pair switching and reconnect for level and chime. Duplicated matching scenarios move to session tests, listed in the PR.
- [ ] `./scripts/check`, the CodeScene safeguard on staged Rust and `./scripts/agent verify` pass.
