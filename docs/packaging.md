# Installing and packaging PlasmaPods

Choose one installation method. A copy in your home directory can shadow the system package. Remove the old installation before switching methods. Updates within the same method keep preferences and history.

## User installation

Follow the [installation steps in the README](../README.md#install-or-update). Run the scripts as your desktop user. For a downloaded tarball, [verify its checksum and build provenance](../CONTRIBUTING.md#releases) before extracting it. Run `./scripts/doctor --prebuilt` inside the extracted folder. For a source build, run `./scripts/doctor`. The installer runs the same checks automatically.

The prebuilt installer starts the service and enables daily updates on first install. For an offline install of an already verified archive, use `./scripts/install --prebuilt --no-auto-update`. A source build installs files only. Run the printed commands to activate it and rebuild manually for updates.

The doctor checks cover the installation files, required commands and either build dependencies or shared libraries for the two executables. They do not connect to your session, Bluetooth or audio server. Check the QML modules and Plasma version listed in the README separately.

The installer replaces the whole widget directory, including old files. Keep local customizations outside it. Both scripts refuse symlinks at installation destinations. If they report an unsafe destination, inspect the path before moving or restoring it.

## System installation

Use the [installer](../README.md#install-or-update) for a new installation. It detects the installed Plasma version, asks before running the package manager with `sudo` and starts the service for the current desktop user. It never switches a per-user installation to a system package. If Pages is still deploying the selected release, retry later or choose the per-user installation explicitly.

The DEB and RPM include the public key and one repository under `https://plasmapods.github.io/packages/`. APT verifies the signed index and package checksums. DNF verifies the metadata and the RPM signature separately. On Fedora, check the fingerprint when DNF asks to import the key. DNF can ask separately for the temporary repository, the RPM and the permanent repository. Confirm each matching prompt so the next refresh can run unattended.

```text
56D5 9FF2 5576 7B8C ADB5  9E69 8663 1200 AADE 5DAA
```

The repository tracks the single recommended release, including prereleases. Updates appear after the repository refresh. Automatic installation depends on local policy for third-party repositories. Neither package installs the per-user update timer. Log out and back in after upgrading to reload both the service and widget.

| System (x86-64) | Check and apply updates | Remove |
| --- | --- | --- |
| Debian 13 / Ubuntu 26.04 | `sudo apt update && sudo apt install --only-upgrade plasmapods` | `sudo apt purge plasmapods` |
| Fedora 45 / 44 | `sudo dnf upgrade --refresh plasmapods` | `sudo dnf remove plasmapods` |
| Arch | `makepkg -si` in `packaging/arch` | `sudo pacman -R plasmapods-git` |

For an older system package through Beta 4, install a repository-enabled version once. On Debian or Ubuntu, [verify the DEB](../CONTRIBUTING.md#verify-a-download) and run `sudo apt install ./plasmapods_*_amd64.deb` in a directory with only that version. On Fedora, remove the old RPM and run the installer to get the signed RPM. This keeps your preferences. Avoid installing the unsigned RPM from GitHub directly.

The [Arch recipe](../packaging/arch/PKGBUILD) follows the upstream Git default branch. Review the recipe and source before building as a regular user with `base-devel` and Git. The VCS version comes from Cargo and the Git revision. To build a specific revision, append `#commit=<full commit ID>` to the Git URL in the recipe. Cargo fetches locked dependencies before the frozen build.

Packages install the CLI and service in `/usr/bin`, the user unit in `/usr/lib/systemd/user`, and the Plasma widget and keyboard shortcut definitions under `/usr/share`. For a manual package install or an additional desktop user, start the service once in that account.

```sh
systemctl --user daemon-reload &&
systemctl --user enable plasmapods.service &&
systemctl --user restart plasmapods.service
```

Add **PlasmaPods** in System Tray Settings or Add Widgets. Log out and back in if Plasma still shows the old widget.

Before removal, disable proximity for each pair and wait for KWallet confirmation. Remove the widget in Plasma and run `systemctl --user disable --now plasmapods.service`. Use the remove command above for system packages or `./scripts/uninstall` for a user installation. Finish with `systemctl --user daemon-reload`. The [user uninstaller](../README.md#uninstall) keeps preferences and battery history.

## Build and verify the release files

Use a clean x86-64 Debian 13 Git checkout with the [build and test dependencies](../README.md#requirements), Python 3.11+, GNU tar, `dpkg-dev`, `binutils`, `rpm`, `rpm2cpio` and `cpio`. Run from the repository root without elevated privileges.

```sh
./scripts/distribute &&
(cd target/dist && sha256sum --check SHA256SUMS)
```

The tarball includes both binaries, tracked source, lockfile, build scripts, license and notices. The native packages reuse those binaries and derive their version from Cargo. A beta suffix such as `-beta.1` becomes `~beta.1` so it sorts before the stable release. The download filenames use `.beta.1` because [GitHub renames special characters](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset). Distribute the matching source archive alongside the packages.

Tests extract the tarball into a temporary home and exercise updates, removal and the demo on a private bus. Native tests inspect both packages and stage the Arch recipe in separate temporary directories. The Arch packaging test uses the local binaries. Run `makepkg` on Arch to verify the full source build.

## Publish the signed repositories

Use the signing machine with GitHub CLI, SSH write access to the site, GnuPG, `apt-utils`, `createrepo-c` and RPM 4.20 with `rpmsign`. The signing key stays in the maintainer’s GnuPG keyring. Back up the private key and revocation certificate securely offline. Only [the public key](../packaging/repository.asc) belongs in Git.

After promoting a release on main, run `./scripts/publish-packages` from the updated checkout. It downloads the selected archive, checks the promoted digest, compares the public key and verifies the DEB and RPM against the checksums in the archive. It builds signed indexes in `target/packages`. Signing changes the repository RPM digest. The GitHub release assets stay unchanged. Signed metadata has no expiry. A stale mirror could keep serving a previously signed version. Compare the version offered by APT or DNF with the first entry in the protected release list after publication.

Run `./scripts/publish-packages --publish` to rebuild and push the signed repositories to `docs/packages` on the website’s `gh-pages` branch. Wait for Pages to deploy before announcing the release. A tag alone does not publish the repositories. Releases through Beta 4 lack the embedded checksums.

To withdraw all packages, merge an empty `packaging/releases.sha256` on main and run `./scripts/publish-packages --publish` from the updated checkout. This replaces both repositories with signed empty indexes and sets `packages/version` to `paused`. Verify that a refresh offers no package. Existing installations are left intact.

For an offline upgrade test, run `bash tests/repositories.sh` after `./scripts/distribute` with the Debian 13, Ubuntu 26.04 and Fedora 45 and 44 Docker images available. The test uses a temporary key, simulated desktop dependencies and isolated package databases.
