# 05: The press-and-hold cycle shows Pending edits

**What to build:** The press-and-hold cycle shows what the session publishes. The unapplied draft, its revision and the Apply button stay in the widget. After a rejection the draft is kept, so Apply can retry it. The cycle's own request list and readback timer go away.

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] The applied cycle shows the published value and state. An unapplied draft is never replaced by a Reading.
- [ ] A rejected Apply keeps the draft and Apply stays enabled. A missing Reading turns the applied cycle unconfirmed.
- [ ] Hiding the page still discards the unapplied edit, as today.
- [ ] Isolated widget tests cover the draft, rejection, a missing Reading, pair switching and reconnect for the cycle. Duplicated matching scenarios move to session tests, listed in the PR.
- [ ] `./scripts/check` and `./scripts/agent verify` pass.
