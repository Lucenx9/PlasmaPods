# Contributing to PlasmaPods

Read the [code of conduct](CODE_OF_CONDUCT.md). Use the [bug or hardware form](https://github.com/Lucenx9/PlasmaPods/issues/new/choose). Keep security problems [private](SECURITY.md).

## Run the widget locally

Install the [build requirements](README.md#requirements) and `plasmawindowed`, then run these commands from a Plasma session. The demo uses a simulated pair on a private D-Bus session and leaves Bluetooth and desktop audio settings alone.

```sh
git clone --depth 1 https://github.com/Lucenx9/PlasmaPods.git
cd PlasmaPods
./scripts/demo
```

## Bug fixes

Reproduce the problem with a synthetic packet, private D-Bus service or demo widget. Add a failing test, make one focused change and prove the test now passes. Use a short-lived branch from current main named as [Conventional Branch 1.1.0](https://conventionalbranch.org/), such as `bugfix/stale-warning`, and write commit subjects and PR titles as [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/), for example `fix(service): keep pending edits on reconnect`. Automated contributors follow [the agent guide](docs/agents/automation.md). Reviewers should inspect the regression itself and what the CI logs actually ran.

1. Install the [build requirements](README.md#requirements), Git, rustup and Python 3.11 or later. Rust is pinned in `rust-toolchain.toml`.
2. Run `cargo build --locked` and `./scripts/check`. This includes the widget in supported languages, private Bluetooth and media scenarios, version checks, translation coverage and idle resource limits.
3. For Rust changes run the CodeScene MCP safeguard on staged files. For the committed patch use `./scripts/codescene origin/main HEAD` with curl and unzip on Linux x86_64.
4. To reproduce CI packaging run `./scripts/distribute` with [these dependencies](docs/packaging.md). Run `./scripts/audit` on Linux x86_64 with ShellCheck installed. These commands download pinned tools and update the RustSec database.
5. For UI changes include demo screenshots. Identify real hardware tests separately. Never let a test write to a real device or change desktop audio settings.

Development and test builds keep file names and line numbers for backtraces. For a debugger session with local variables and types, run `CARGO_PROFILE_DEV_DEBUG=full cargo build --locked` or `CARGO_PROFILE_TEST_DEBUG=full cargo test --locked --no-run`.

## Releases

1. Set the intended version with `./scripts/version set 0.1.0-beta.10`, move the `Unreleased` entries in `CHANGELOG.md` under a heading with that version and today's date, update the comparison links, and review the changes through a PR. After [both native builds and the combined release](docs/packaging.md#assemble-one-release) pass the gate on main, a maintainer pushes the matching annotated tag. Never move a published tag.
2. Wait for the release workflow to publish the tested packages and build attestations. Beta tags create prereleases.
3. From that tagged revision, run `./scripts/release-checksum x86_64` and `./scripts/release-checksum aarch64` with an authenticated GitHub CLI. Each command verifies the archive and shared checksum manifest against the release workflow, tag and commit. Stop if verification fails.
4. Review the printed entries together in a separate PR. Put the x86-64 line in `packaging/releases.sha256` and the ARM64 line in `packaging/aarch64/releases.sha256`. Keep the same tag for both. Each list contains one lowercase SHA-256 digest, two spaces and `vVERSION/plasmapods-linux-MACHINE.tar.gz`. A stable per-user installation skips prereleases. All three package repositories follow the promoted release, including betas. Empty both lists to [pause distribution](docs/packaging.md#publish-the-signed-repositories).
5. After merge, wait for [Publish package repositories](.github/workflows/publish-packages.yml) to [verify the files served by Pages](docs/packaging.md#publish-the-signed-repositories) before announcing the release. The installer and timer verify the approved list on protected main against the signature on Pages, then check the archive digest locally. The original Beta 4 archive is pinned by digest for migration. They do not independently verify the build attestation.
6. Submit the ARM64-capable widget to KDE Store only after both release lists are populated and the service packages are live. Verify the release’s `plasmapods.plasmoid` and [test first-run setup](docs/packaging.md#kde-store-widget) on both architectures. Store submission is a separate manual step. Keep the widget ID `io.github.Lucenx9.PlasmaPods.Store` when updating the listing.

### Verify a download

Download your chosen package and `SHA256SUMS` from the same [release](https://github.com/Lucenx9/PlasmaPods/releases) into an empty directory. Use a current authenticated GitHub CLI to check the attestation, then check the package against the manifest.

**Beta 10 only.** The [tag build](https://github.com/Lucenx9/PlasmaPods/actions/runs/53151199853) passed its checks but skipped publication. The [recovery workflow](https://github.com/Lucenx9/PlasmaPods/actions/runs/53158270362) verified and published the original files without rebuilding them. Its attestation identifies the recovery commit on `main`. Check both that commit and the original manifest digest.

```sh
repo=Lucenx9/PlasmaPods
gh attestation verify SHA256SUMS --repo "$repo" --source-ref refs/heads/main \
  --source-digest 77814870ca0de7b527fa6ae3c24ebd5232c8429f \
  --signer-workflow "$repo/.github/workflows/check.yml" --deny-self-hosted-runners &&
echo '74aed703da92479fb40efea984abdb192d1016f07e9df1b9b890fd4e3350e78d  SHA256SUMS' | sha256sum --strict --check &&
sha256sum --check --ignore-missing SHA256SUMS
```

**Other releases.** Set `tag` to the version you downloaded.

```sh
tag=v0.1.0-beta.9
repo=Lucenx9/PlasmaPods
gh attestation verify SHA256SUMS --repo "$repo" --source-ref "refs/tags/$tag" \
  --signer-workflow "$repo/.github/workflows/check.yml" --deny-self-hosted-runners &&
sha256sum --check --ignore-missing SHA256SUMS
```

Confirm that the chosen package is listed as `OK`. If a release has a defect, revert the change in a PR, test again and issue a new version.
