# 06: The listening mode uses Pending edits

**What to build:** A listening mode change becomes a Pending edit like any other setting. The session's separate mode `pending` value stops driving the widget. Users still see the same two errors when the AirPods select a different mode or do not confirm it, and a manual mode is still saved only when confirmed.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] Choosing a mode publishes a Pending edit, which a matching Reading confirms.
- [ ] A different mode Reading shows "AirPods selected a different listening mode". A missing Reading after the deadline shows "AirPods did not confirm the listening mode". Both are unchanged and translated.
- [ ] A manual mode is saved only on confirmation. Choosing the current mode needs no write but supersedes a pending save, as the existing lifecycle test pins.
- [ ] Readback suppression while a mode change is pending keeps working.
- [ ] Session tests cover mode confirmation, mismatch and expiry through the shared interface. Isolated widget tests cover the mode buttons' draft, a missing Reading, pair switching and reconnect.
- [ ] `./scripts/check`, the CodeScene safeguard on staged Rust and `./scripts/agent verify` pass.
