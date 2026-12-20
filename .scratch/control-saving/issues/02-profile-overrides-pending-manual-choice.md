# A listening profile can override a pending manual choice

Status: needs-triage

Start with a Reading of 49 for `level`, then manually choose 0. Before the next Reading, apply a preset with level 49. Both `Preset::reconnect_changes` and `Preset::profile_changes` return `[("level", 49)]`, even though 49 matches the last Reading. A preset with level 80 schedules 80 instead. The existing test `preset_reverses_an_opposite_pending_command` in `src/preferences.rs` deliberately pins the reversal with a Reading of 20 and a pending choice of 80.

This predates the pending edits refactor and ticket 07 preserves it. Should explicitly applying a listening profile override a pending manual edit as the user's latest choice, while automatic reconnect always preserves the manual edit? Protecting every pending edit except mode in both paths would also let us remove `answered_earlier` and its bookkeeping from `src/edits.rs`.
