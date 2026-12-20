# A listening profile can override a pending manual choice

Status: resolved

Start with a Reading of 49 for `level`, then manually choose 0. Before the next Reading, apply a preset with level 49. Both `Preset::reconnect_changes` and `Preset::profile_changes` return `[("level", 49)]`, even though 49 matches the last Reading. A preset with level 80 schedules 80 instead. The existing test `preset_reverses_an_opposite_pending_command` in `src/preferences.rs` deliberately pins the reversal with a Reading of 20 and a pending choice of 80.

This predates the pending edits refactor and ticket 07 preserves it. Should explicitly applying a listening profile override a pending manual edit as the user's latest choice, while automatic reconnect always preserves the manual edit? Protecting every pending edit except mode in both paths would also let us remove `answered_earlier` and its bookkeeping from `src/edits.rs`.

## Comments

Only an explicit Apply supersedes an opposite Pending edit for a non-mode setting with a Reading. Pinned reconnect and app rules skip sent and unconfirmed non-mode edits. Only pinned reconnect can fill a missing Reading. Mode handling and saved per-pair choices stay unchanged. Capture already checks the Pending edit directly, so the session no longer tracks whether an earlier write received a Reading.

The four preferences and isolated A3048 session regressions failed on 2073754 and passed after the fix. They cover applying 49 or 80 over zero before and after the earlier Reading, keeping saved zero, and preserving Off and zero on restore.

Review found that switching from Music to Game could also override zero after 49 → 0 → Reading 49. Both app-rule regressions failed on the initial PR and passed after distinguishing explicit Apply from app detection. Game now preserves the sent or unconfirmed zero, changes Personalized Volume and skips Conversation Awareness without a Reading.
