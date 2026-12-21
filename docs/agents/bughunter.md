# Review functional regressions

Open a new session at the root of a trusted clone with symlinks enabled. In Codex ask
`$plasmapods-bughunter Review the current diff for functional regressions`.
In Claude Code ask
`/plasmapods-bughunter Review the current diff for functional regressions`.
Both resolve to [the same instructions](../../.agents/skills/plasmapods-bughunter/SKILL.md).
No global installation is needed. A review leaves the checkout unchanged unless
you ask for changes. For a handoff, specify the existing local ticket.

## Compare triage with and without the skill

Use Python 3.11+ and a clone containing the fixes and their parents. For a shallow
clone, fetch the missing history first. Run these offline checks manually.
The default project checks work in shallow clones and skip this benchmark.

```sh
python3 benchmarks/test_bughunter.py
python3 benchmarks/bughunter.py
```

The following commands use authenticated clients, send historical source excerpts
and scenarios to the selected provider and consume quota. Each full run makes
32 calls. Add `--case profile` for four calls. The optional `--repeat N`
multiplies the call count and reverses the order on even trials. Use `--model` to pin the same
available model throughout each run. Keep raw results in the ignored target directory.

```sh
mkdir -p target/bughunter
python3 benchmarks/bughunter.py --agent codex --model gpt-6.3-astra > target/bughunter/codex.jsonl
python3 benchmarks/bughunter.py --agent claude --model claude-opus-5-5 > target/bughunter/claude.jsonl
```

Each call starts a fresh CLI session in an empty temporary directory. The script
passes the same text twice, adding only the skill body in one condition. It
alternates which condition goes first between the parent and fix. It withholds
commit IDs, tests and expected answers. This measures reasoning about a specified
scenario. Skill discovery, autonomous bug discovery and running tests are separate
tasks. Codex ignores the user configuration file but can still see user-level
AGENTS.md instructions, skills and hooks. Use a clean profile without a global
copy of this skill and keep the environment fixed across comparisons. Claude
runs in safe mode. The tested versions are Codex CLI 0.179.0 and Claude Code 2.1.353.

The first four pairs informed the skill design at `e21878d`. Use them for
calibration. The two battery pairs were selected after the first draft, taking
the first widget and service fixes after skipping 24 fixes in that history.
The last two cases test ADR-0002. The model has to construct an event sequence
or explain why none can violate the rule. Manually check the trace against
[the ADR](../adr/0002-session-owns-pending-edits.md) before trusting a verdict.

| Case | Fix | Regression and control |
| --- | --- | --- |
| version | [4ef9752](https://github.com/Lucenx9/PlasmaPods/commit/4ef97528a2bb2f416f104632df23460cd7e5b660) | The visible page keeps the previous version or refreshes it when the revision drops. |
| error | [61a2d9e](https://github.com/Lucenx9/PlasmaPods/commit/61a2d9e16c38894f1375c777a6d53e163355b1f5) | A rejected check persists or clears when an older service takes over. |
| history | [84ab0ef](https://github.com/Lucenx9/PlasmaPods/commit/84ab0ef699cfa43629c99415cf8eb98e6d5edada) | Saved battery history accepts or rejects a level of 101. |
| profile | [3cf12b7](https://github.com/Lucenx9/PlasmaPods/commit/3cf12b71dac581989f4bea6e945e74a3a88fdbe3) | Reconnect overwrites or preserves a pending zero. Explicit Apply takes precedence in both versions. |
| charging | [65afdfd](https://github.com/Lucenx9/PlasmaPods/commit/65afdfd47b00d0e0005e7496e28e856ab0713f10) | The bolt appears for a missing level or only for the measured zero. |
| sharing | [071ca08](https://github.com/Lucenx9/PlasmaPods/commit/071ca0899b9d363c6464988cc43760f9ffdf04ed) | After a failure and quick off/on, battery sharing stays blocked or retries. |
| compatibility | [9a0f48e](https://github.com/Lucenx9/PlasmaPods/commit/9a0f48e5a5a73521250b472691954cd8e3b4b426) | Internal Allow Off bookkeeping can outlive a settled toggle. Both widget versions must agree on the toggle. |
| speech | [cb12b5c](https://github.com/Lucenx9/PlasmaPods/commit/cb12b5c1f8416a680b6e07b21e96177107af7b50) | An outstanding or reported Off can block speech even when the last user choice was On. |

The summary on stderr counts detected regressions on parents and false alarms
on fixes. Exact matches require both the right verdict and the predicted outcome.
Inspect the evidence manually, as the scorer checks only that it is present.
JSON Lines include elapsed seconds, CLI usage and reported cost in USD where
available. A missing price is unknown. A single JSON code fence is accepted.
Timeouts and malformed answers count
as invalid and remain in the denominator. A CLI failure such as a login or
quota error stops the run with a nonzero exit status. Keep partial results
separate. Match rows on case, broken and trial to inspect paired differences.

Compare conditions within each model. Repeat before drawing conclusions. A
perfect score in both conditions leaves no room to measure improvement on this set.
