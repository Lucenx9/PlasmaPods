# 07: Remove the old sent and pending state

**What to build:** This is the "contract" step of ADR-0002. Every AACP control now reads Pending edits. The session stops publishing the old `sent` map and the top-level mode `pending`, and the code that only served them goes away.

**Blocked by:** 02, 03, 04, 05, 06

**Status:** ready-for-agent

- [ ] The published state no longer contains the `sent` map or the mode `pending`, and no widget or test refers to them.
- [ ] These Rust readers use Pending edits with the same meaning:
  - conversation disabling;
  - confirmed-enabled modes and cycle masks;
  - preset capture;
  - reconnect changes;
  - the missing-report readback.

  Their existing tests pass.
- [ ] The superseded counters for allowOff and conversation are gone. Their behaviour is covered by session tests from 04.
- [ ] The widget's shared readback timer is deleted. Every wrapper left shallow by the migration is deleted or justified by the deletion test.
- [ ] `./scripts/check`, the CodeScene safeguard on staged Rust and `./scripts/agent verify` pass. The PR reports the net change in lines and tests.
