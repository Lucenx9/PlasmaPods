# Internal issues

Incoming reports follow the [GitHub workflow](automation.md). Keep internal specs in `.scratch/<feature>/spec.md` and tickets in `.scratch/<feature>/issues/NN-<slug>.md`, one per file, numbered from `01`. Ticket numbers are local to the feature.

Use a `Status:` line near the top of each ticket.

- `needs-triage` awaits evaluation. Use `needs-info` when evidence is missing.
- `ready-for-agent` has a defined outcome and a safe, isolated way to verify it.
- `ready-for-human` needs human judgment or hardware. Use `wontfix` for declined work.
- Set `claimed` when work starts and `resolved` when it passes verification. Append discussion and verification notes under `## Comments`.

## Wayfinding operations

For `/wayfinder`, keep Notes, Decisions-so-far and Fog in `map.md` beside the issues directory. Each ticket contains a question, a `Type:` of `research`, `prototype`, `grilling` or `task`, and any dependencies in `Blocked by: NN, NN`.

Claim the lowest-numbered open, unclaimed ticket whose dependencies are all resolved. Save its status before starting. On resolution, add `## Answer` and link to it with a short summary in Decisions-so-far.
