# Automation review from dcf2a3e

Two independent reviews covered the initial automation changes. These notes record the findings and the follow-up.

## Standards

1. Hard violation of the read-only PR policy in the original workflow. Moved CodeQL upload to a distinct main-only job. The scan produces local SARIF and rejects severe findings even on forks.
2. The policy step ran after a checkout script. It now runs first from the trusted base under isolated Python with a read-only token.
3. Both READMEs and the packaging guide mentioned only checksums. They now link to provenance verification.
4. The hook and branch policy accepted different branch names and the stamp identified only a commit. Matching now requires a canonical issue branch and its exact verified commit.
5. The claim and verification commands duplicated main discovery. Both now call fetch_main.
6. Beta version conversion appears in multiple packaging paths. Retained the simple native version convention and an independent test oracle.
7. The test mutation loops repeated setup and the agent policy used an unclear path variable. Kept protocol cases distinct where their invariants differ and named the policy predicate has_regression_candidate.

## Spec

1. “CodeScene before committing Rust” was only documented. Claim now installs a staged Rust check. A temporary repository verified a real staged delta.
2. “Enable GitHub security tools” required manual configuration. The maintainer settings command now includes an explicit security option.
3. “Tag-driven checksummed prereleases” also permitted stable releases. Both paths are documented. Only a maintainer can create a matching release tag.
4. The first integration PR could lack the base version of the policy. Only agent branches invoke the trusted base script. Missing policy fails closed for those branches.
5. “Never grant a PR write credentials” also applies to CodeQL. The reporting job only receives a write token for main.
6. “Agents take scoped issues” requires excluding hardware work and handling withdrawn eligibility. Recheck labels during verification and CI. A maintainer must close a pending PR or stop auto-merge if approval is withdrawn after checks.
7. “Regression evidence” was too weak with a branch exemption, comment-only test changes and no required review. Reject trivial test edits, require one approval and limit agent hooks to canonical issue branches. Separate non-admin identities and human review remain necessary.
8. “Repeatable installs, updates and removal” failed for symlink ancestors of a custom data directory. Reproduced in a temporary home. Both installation and removal now reject the path before writing.

Standards had seven findings, led by PR write permissions. Spec had eight findings, led by the same permission exposure and incomplete scope enforcement.
