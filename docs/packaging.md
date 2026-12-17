# Installing and packaging PlasmaPods

Choose one installation method. A copy in your home directory can shadow the system package. Remove the old installation before switching methods. Updates within the same method keep preferences and history.

## User installation

Follow the [installation steps in the README](../README.md#install-or-update). Run the scripts as your desktop user. For a downloaded tarball, [verify its checksum and build provenance](../CONTRIBUTING.md#releases) before extracting it. Run `./scripts/doctor --prebuilt` inside the extracted folder. For a source build, run `./scripts/doctor`. The installer runs the same checks automatically.

The prebuilt installer starts the service and enables daily updates on first install. For an offline install of an already verified archive, use `./scripts/install --prebuilt --no-auto-update`. A source build installs files only. Run the printed commands to activate it and rebuild manually for updates.

### Per-user updates

The timer checks daily and catches up on missed runs after login. The widget shows the running service version and the last result available from the systemd user session. **Check for updates** starts the same service without changing the timer setting. Running the installer again also queues a check. To inspect the log, run `journalctl --user -u plasmapods-update.service`.

The updater checks the approved list on protected `main` against its detached signature on Pages, using the locally installed public key and `gpgv` or `sqv`. It verifies the archive digest and version before starting the installer. Missing or invalid signatures stop the update. During publication, Pages may briefly serve an older signature. Retry after deployment.

Transient network errors trigger up to three retries with delays of 5, 15 and 60 minutes. To cancel a pending retry, stop `plasmapods-update.service` in your user session. After restarting an active service, the installer requests a read-only D-Bus snapshot. If the service fails to respond, it restores the previous files and restarts the previous service. A stopped service stays stopped. Successful updates use `notify-send` when available.

The original Beta 4 archive remains installable by its exact pinned SHA-256 digest. Updaters shipped through Beta 4 still use the protected checksum list for the transition. The new installer installs the public certificate for subsequent checks. If you have Beta 2, rerun the installer once.

The doctor checks cover the installation files, required commands and either build dependencies or shared libraries for the two executables. They do not connect to your session, Bluetooth or audio server. Check the QML modules and Plasma version listed in the README separately.

The installer replaces the whole widget directory, including old files. Keep local customizations outside it. Both scripts refuse symlinks at installation destinations. If they report an unsafe destination, inspect the path before moving or restoring it.

## System installation

Use the [installer](../README.md#install-or-update) for a new installation. It detects the installed Plasma version, asks before running the package manager with `sudo` and starts the service for the current desktop user. It never switches a per-user installation to a system package. If Pages is still deploying the selected release, retry later or choose the per-user installation explicitly.

The DEB and RPM include the public key and one repository under `https://plasmapods.github.io/packages/`. APT verifies the signed index and package checksums. DNF verifies the metadata and the RPM signature separately. On Fedora, check the fingerprint when DNF asks to import the key. DNF can ask separately for the temporary repository, the RPM and the permanent repository. Confirm each matching prompt so the next refresh can run unattended. The fingerprint below identifies the primary key. Its signing subkey is included in the same certificate.

```text
56D5 9FF2 5576 7B8C ADB5  9E69 8663 1200 AADE 5DAA
```

On Arch Linux, CachyOS, EndeavourOS, Garuda and Manjaro, the installer checks for Plasma 6.3 and glibc 2.39 or newer. It verifies the package checksum and detached signature before using `sudo`. Confirming with **Enter** or **Y** lets the installer locally sign the key above in Pacman’s system keyring. Pacman will trust that key for packages from any repository. Choose **n** for a per-user installation if you prefer to avoid this.

The first install uses `pacman -U` without refreshing the system databases. The installer appends the following entry to the end of `/etc/pacman.conf`, so existing repositories keep priority. Pacman requires signatures for the database and packages. Your next full upgrade with `sudo pacman -Syu`, `paru -Syu` or `yay -Syu` includes the new repository.

```ini
[plasmapods]
SigLevel = Required TrustedOnly
Server = https://plasmapods.github.io/packages/arch/
```

The repository tracks the single recommended release, including prereleases. Updates appear after the repository refresh. Automatic installation depends on local policy for third-party repositories. None of the packages install the per-user update timer. Log out and back in after upgrading to reload both the service and widget.

| System (x86-64) | Check and apply updates | Remove |
| --- | --- | --- |
| Debian 13 / Ubuntu 26.04 | `sudo apt update && sudo apt install --only-upgrade plasmapods` | `sudo apt purge plasmapods` |
| Fedora 45 / 44 | `sudo dnf upgrade --refresh plasmapods` | `sudo dnf remove plasmapods` |
| Arch and supported derivatives | `sudo pacman -Syu` | `sudo pacman -R plasmapods` |
| Arch (Git build) | `makepkg -si` in `packaging/arch` | `sudo pacman -R plasmapods-git` |

After removing the Pacman package, remove the three-line entry above from `/etc/pacman.conf`. If you no longer use this key, run `sudo pacman-key --delete 56D59FF255767B8CADB59E6986631200AADE5DAA`.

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

Use a clean x86-64 Debian 13 Git checkout with the [build and test dependencies](../README.md#requirements), Python 3.11+, GNU tar, `gpg`, `gpg-agent`, `gpgv`, `dpkg-dev`, `binutils`, `rpm`, `rpm2cpio`, `cpio`, `makepkg`, `pacman-package-manager`, `libarchive-tools` and `zstd`. Run from the repository root without elevated privileges.

```sh
./scripts/distribute &&
(cd target/dist && sha256sum --check SHA256SUMS)
```

The tarball includes both binaries, tracked source, lockfile, build scripts, license and notices. The native packages reuse those binaries and derive their version from Cargo. For DEB and RPM, a beta suffix such as `-beta.1` becomes `~beta.1` so it sorts before the stable release. Their download filenames use `.beta.1` because [GitHub renames special characters](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset). The [Arch binary package](../packaging/arch/release.PKGBUILD) uses `0.1.0beta.1` so `vercmp` orders it before `0.1.0`. Distribute the matching source archive alongside the packages.

Tests extract the tarball into a temporary home and exercise updates, removal and the demo on a private bus. Native tests inspect all three packages and stage the Arch Git recipe in separate temporary directories. The Arch packaging test uses the local binaries. Run `makepkg` on Arch to verify the full source build.

## Publish the signed repositories

Merging a change to [the approved release list](../packaging/releases.sha256) on `main` triggers [Publish package repositories](../.github/workflows/publish-packages.yml). The first entry selects one release for APT, DNF and Pacman. Creating a tag alone does not publish packages. Releases through Beta 4 lack the embedded checksums.

The workflow checks the list against `main` before signing and again before pushing. It signs the exact list, including an empty one, and publishes `packages/releases.sha256.sig` with the repositories. It verifies the archive digest, the public key and all three package checksums. The publisher signs the Arch package and both Pacman indexes with detached signatures. Signing changes the repository RPM digest. The GitHub release assets stay unchanged.

After the push, the workflow downloads the version, indexes, signatures and packages from Pages and compares them with the files it just published. Allow up to 15 minutes for this step. If it fails, check the website’s Pages deployment and the last path in the log. The push may already be live. To retry, run **Publish package repositories** from the Actions tab on `main`.

To withdraw all packages, merge an empty list. The workflow publishes signed empty indexes and sets the version to `paused`. Already installed packages stay in place. Signed indexes have no expiry, so a stale mirror can keep offering an older signed version.

### Signing and site access

The `package-publishing` GitHub environment allows deployments only from the `main` branch. Keep administrator bypass disabled. Review changes to the publishing workflow and [publisher](../scripts/publish-packages) as carefully as changes to the release list.

- `PACKAGE_SIGNING_SUBKEY` contains an ASCII-armored GnuPG signing subkey. Keep the primary private key and revocation certificate off GitHub. Include the public subkey in [the certificate](../packaging/repository.asc) before tagging a release. When the certificate changes, update the binary certificate digest in [the installer](../scripts/get). Keep a signing key trusted by existing installations available during key rotation.
- `SITE_DEPLOY_KEY` is an SSH deploy key with write access only to `PlasmaPods/plasmapods.github.io`. The publisher updates `docs/packages` on `gh-pages`. The workflow pins [GitHub’s Ed25519 host key](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints).

For a local rehearsal with the matching signing key, GitHub CLI, GnuPG, `apt-utils`, `createrepo-c`, `rpmsign` and `repo-add`, run `./scripts/publish-packages`. This writes signed indexes to `target/packages`. The `--publish` option also pushes to the live website and requires SSH write access.

The release gate tests signed upgrades on Debian 13, Ubuntu 26.04, Fedora 45, Fedora 44 and Arch Linux. It also checks fresh Fedora 45 and Arch installations, rejection of an invalid Pacman index signature and package withdrawal. The tests use temporary keys, simulated desktop dependencies and isolated package databases. To reproduce them locally, run `bash tests/repositories.sh` after `./scripts/distribute` with the five Docker images available.
