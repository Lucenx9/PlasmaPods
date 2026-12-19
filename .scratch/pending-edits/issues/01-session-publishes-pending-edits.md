# 01: The session publishes Pending edits

**What to build:** For each AACP-confirmed setting, the session tracks the writes that no **Reading** has answered yet. It decides the displayed value and whether each **Pending edit** is sent or unconfirmed, and publishes both alongside the existing `sent` map. That map stays unchanged, so the widget keeps working while each control family migrates. This is the "expand" step of ADR-0002, and the matching rule and deadline from the spec live here.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Each write the session sends for an AACP setting is recorded as a Pending edit in write order.
- [ ] The spec's matching rule decides which Pending edits a Reading answers. A Reading equal to the latest write confirms everything. A Reading equal to an earlier write answers that write and the ones before it, and later writes stay pending. A Reading equal to none answers all and is displayed. A repeated Reading counts like any other.
- [ ] Four seconds after its write, a Pending edit becomes unconfirmed and keeps the explicit choice as the displayed value. A later Reading replaces it. The request loop owns the timer, as it does for the mode today, and unrelated requests do not extend it.
- [ ] A session reset (pair switch, link start, end or failure, disconnect) clears every Pending edit. Replay records its writes as Pending edits.
- [ ] Each setting with a Pending edit publishes its value and state (sent or unconfirmed). The published fields are documented where the widget and the tests can find them, and every later ticket keeps their names.
- [ ] Session tests drive writes, AACP byte frames and expiry through the session's interface, and assert only published values and states. They cover:
  - a Reading before the reply;
  - a repeated Reading;
  - a reversal with late, out-of-order or repeated Readings;
  - a Reading that matches no write;
  - expiry followed by a later Reading;
  - reset and replay.

  No test uses a bus, Bluetooth or demo writes.
- [ ] The existing `sent` map, mode `pending`, widget and all current tests are unchanged and still pass.
- [ ] `./scripts/check`, the CodeScene pre-commit safeguard on staged Rust and `./scripts/agent verify` pass.
