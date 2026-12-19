# 08: Decide whether the Output needs Pending edits

**What to build:** Volume and mute are confirmed by the **Output**, not the AirPods. The session already publishes the Output Reading before it replies, so they may need no Pending edit. Settle this with evidence, then either move them onto Pending edits or reduce them to a draft that lasts until the reply.

**Blocked by:** 03

**Status:** ready-for-agent

- [ ] The PR states, with evidence from the session's publish order and the mixer tests, whether an Output Reading can arrive after the reply. Inference and observation are kept distinct.
- [ ] If it can, volume and mute publish Pending edits through the same interface and rule as the other settings, and losing the Output clears them.
- [ ] If it cannot, the volume slider and mute keep only a draft until the reply. Their request lists and readback timers are deleted, and the decision is recorded in the spec's further notes.
- [ ] Existing volume and mute tests pass, including the cases for Output loss, drag during pair switch and a rejected follow-up. Duplicated scenarios are deleted, listed in the PR.
- [ ] `./scripts/check`, the CodeScene safeguard on staged Rust and `./scripts/agent verify` pass.
