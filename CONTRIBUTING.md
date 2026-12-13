# Contributing to PlasmaPods

Read the [code of conduct](CODE_OF_CONDUCT.md). Use the [bug or hardware form](https://github.com/Lucenx9/PlasmaPods/issues/new/choose). Keep security problems [private](SECURITY.md).

## Bug fixes

Reproduce the problem with a synthetic packet, private D-Bus service or demo widget. Add a failing test, make one focused change and prove the test now passes. Use a short-lived branch from current main. Automated contributors follow [the agent guide](docs/agents/automation.md). Reviewers should inspect the regression itself and what the CI logs actually ran.

1. Install the [build requirements](README.md#requirements), Git, rustup and Python 3.11 or later. Rust is pinned in `rust-toolchain.toml`.
2. Run `cargo build --locked` and `./scripts/check`. This includes the widget in supported languages, private Bluetooth and media scenarios, version checks, translation coverage and idle resource limits.
3. For Rust changes run the CodeScene MCP safeguard on staged files. For the committed patch use `./scripts/codescene origin/main HEAD` with curl and unzip on Linux x86_64.
4. To reproduce CI packaging run `./scripts/distribute` with [these dependencies](docs/packaging.md). Run `./scripts/audit` on Linux x86_64 with ShellCheck installed. These commands download pinned tools and update the RustSec database.
5. For UI changes include demo screenshots. Identify real hardware tests separately. Never let a test write to a real device or change desktop audio settings.

## Releases

A maintainer runs `./scripts/version set 0.1.0-beta.2` with the intended version. Update the pinned tag in `scripts/get` and both READMEs and review the changes through a PR. After the checks pass on main, a maintainer may push the matching annotated tag, for example `v0.1.0-beta.2`. The workflow rejects mismatched tags and commits outside main. It tests, packages and attests the same files, generates notes and marks beta tags as prereleases. Publishing requires an explicit tag push. Never move a published tag.

### Verify a download

Download your chosen package and `SHA256SUMS` from the same [release](https://github.com/Lucenx9/PlasmaPods/releases) into an empty directory. Use a current authenticated GitHub CLI. Set the tag to the release you selected.

```sh
tag=v0.1.0-beta.2
repo=Lucenx9/PlasmaPods
gh attestation verify SHA256SUMS --repo "$repo" --source-ref "refs/tags/$tag" \
  --signer-workflow "$repo/.github/workflows/check.yml" --deny-self-hosted-runners &&
sha256sum --check --ignore-missing SHA256SUMS
```

Confirm that the chosen package is listed as `OK`. The [per-user installer instructions](README.md#install-or-update) verify the archive directly against its attestation. If a release has a defect, revert the change in a PR, test again and issue a new version.
