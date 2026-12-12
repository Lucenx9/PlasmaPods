# Build user installer lifecycle and native package formats including tests.

Status: resolved

Blocked by: None

## Comments

The user installer checks dependencies, replaces the widget on update and rejects redirected installation paths. Removal preserves preferences and history. The native packages and Arch recipe share a staged system layout. See [the packaging guide](../../../docs/packaging.md).

Verified with ShellCheck and existing release binaries on Debian 13. A temporary tar built with pending files passed `bash tests/package.sh`, including private D-Bus and KGlobalAccel. `./scripts/native-packages` and `bash tests/native-packages.sh` passed for the checkout version and a temporary beta manifest. The test exercises Arch versioning and package staging. Full `makepkg` needs an Arch host. No package was installed and no real services were touched.
