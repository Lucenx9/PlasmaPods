# 04: Device toggles show Pending edits

**What to build:** The conversation, allowOff, optimized and microphone toggles show what the session publishes, including conversation changed from the tray action. The microphone choice that goes through the microphone side records its write as a Pending edit like the others. Service-preference toggles, stem and mute keep their current behaviour.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] Each device toggle shows the published value and state. A draft lasts until the reply and is dropped on error.
- [ ] The current allowOff and conversation reversal tests pass as session tests through the matching rule. Any case where the rule needs an exception is documented next to the rule and pinned by a test.
- [ ] The microphone side writes a Pending edit and is confirmed by its Reading.
- [ ] Service-preference toggles, stem and mute are unchanged, and their tests pass.
- [ ] Isolated widget tests cover the draft, revert on error, a missing Reading, pair switching and reconnect for device toggles. Duplicated matching scenarios move to session tests, listed in the PR.
- [ ] `./scripts/check`, the CodeScene safeguard on staged Rust and `./scripts/agent verify` pass.
