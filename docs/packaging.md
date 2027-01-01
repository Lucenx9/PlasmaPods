# Installing and packaging PlasmaPods

Choose one installation method. A copy in your home directory can shadow the system package. Remove the old installation before switching methods. Updates within the same method keep preferences and history.

[Install or update](../README.md#install-or-update) · [Per-user updates](#per-user-updates) · [System packages](#system-installation) · [Troubleshooting](#troubleshoot-updates) · [Release builds](#build-and-verify-the-release-files) · [Publishing](#publish-the-signed-repositories)

## KDE Store widget

The [Beta 10 release](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.10) includes a standalone widget and separate service packages. Both support x86-64 and ARM64. On ARM64, use the Beta 9 widget or later and check the [ARM64 release list](../packaging/aarch64/releases.sha256) for an available service. Setup requires Plasma 6.3 or later on 64-bit Linux, the Plasma5Support executable engine, a systemd user session, curl, Python 3 and either gpgv or sqv.

![PlasmaPods setup with APT selected and a per-user alternative](images/store-setup.png)

1. Add **PlasmaPods** to your panel. For a local test, [verify the download](../CONTRIBUTING.md#verify-a-download) and use Plasma’s **Install Widget From Local File** with `plasmapods.plasmoid`.
2. Open the widget. It checks the distribution, installed tools and service files locally. If the service is already installed, choose **Start service**. A running service needs no setup.
3. On a compatible system, the widget selects APT, DNF or Pacman by default. Choose **Install with** the suggested manager and authorize the installation in the desktop’s Polkit dialog. The dialog can show `/usr/bin/bash` because the widget passes a setup script to `pkexec`. Only approve the request if you trust the installed widget and just chose a system package. This adds the [signed repository](#verify-the-signing-key). Pacman trusts its key system-wide. Cancelling leaves the choice with you.
4. To avoid administrator access, choose **Only for me** and **Install for me** instead. This is the only installation offered on Fedora Atomic, on unsupported distributions and without `pkexec`. It enables [daily service updates](#per-user-updates).

The widget starts the service for your account and enables it at login. Debian packages [pkexec](https://packages.debian.org/trixie/pkexec) separately from the desktop agent. Install it and reopen the widget to enable APT. If the desktop has no graphical Polkit agent, choose **Only for me**. A failed package installation never switches methods automatically. If Fedora installed the RPM but could not refresh the repository, [finish DNF setup](#troubleshoot-updates).

For a local installation, update the widget with the new `plasmapods.plasmoid` from [GitHub Releases](https://github.com/Lucenx9/PlasmaPods/releases). For a Store installation, update the widget through the Store. The service updates separately using the method you chose during setup. In the [system package commands](#system-installation), substitute `plasmapods-service` for `plasmapods`. The two packages conflict because both supply the same service. For a per-user installation, the updater tracks the service version in `$XDG_DATA_HOME/plasmapods-service.json` and leaves the widget alone.

Removing the widget does not remove a service that other widgets or accounts may use. Follow the [uninstall instructions](../README.md#uninstall) to remove the service separately.

## User installation

Run the [installer](../README.md#install-or-update) as your desktop user. Choose **n** at `[Y/n]` or pass `--user` to install for your account. This is also the default without a controlling terminal, without `sudo`, on Fedora Atomic and on distributions without a compatible package option.

For a downloaded archive, [verify the download](../CONTRIBUTING.md#verify-a-download) before extracting it. From the extracted directory, run `./scripts/install --prebuilt`. For an offline install with daily checks disabled, use `./scripts/install --prebuilt --no-auto-update`. A source checkout uses `./scripts/install` instead. Run its printed commands to activate the service and rebuild manually for updates.

The installer runs `./scripts/doctor --prebuilt` or `./scripts/doctor` to check files, commands and libraries. Check the [Plasma and QML requirements](../README.md#requirements) separately. Keep customizations outside the widget directory because an upgrade replaces it.

### Per-user updates

The first prebuilt install normally starts the service and enables a [daily timer](../packaging/plasmapods-update.timer). The timer runs within an hour of midnight and catches up on missed runs after login. Run these commands as the desktop user.

| Task | Command |
| --- | --- |
| See the next check | `systemctl --user list-timers --all plasmapods-update.timer` |
| Check now and install an available update | `systemctl --user start --no-block plasmapods-update.service` |
| Disable daily checks | `systemctl --user disable --now plasmapods-update.timer` |
| Resume daily checks | `systemctl --user enable --now plasmapods-update.timer` |
| Read recent results | `journalctl --user -u plasmapods-update.service -n 50 --no-pager` |

**Check for updates** in the widget starts the same service. The updater keeps the last successful result and time in `$XDG_RUNTIME_DIR/plasmapods-update.json` for the user session, even with the timer disabled. A manual check leaves your timer setting unchanged. If an update is killed before it has replaced every file, the next check installs it again. If the widget folder itself went missing at that moment, run the installer again. A later update, or removing PlasmaPods, deletes the hidden folders left behind. A successful update can show a notification with release notes if `notify-send` is installed.

The [updater](../scripts/update) verifies the approved list for the local architecture on protected `main` against its signature on Pages, using the installed public key and `gpgv` or `sqv`. It checks the archive digest and widget version before installation. If an active service fails its startup check, the installer restores the previous files and restarts the previous service. A stopped service stays stopped.

### Upgrading from an older beta

Beta 4’s installer only supports per-user installs. Its original archive is pinned by SHA-256. Existing updaters through Beta 4 read the protected checksum list during migration. Before the first signed update, make sure `gpgv` or `sqv` is installed. If both are missing, install one and [run a manual check](#per-user-updates). The update installs the certificate for subsequent signature checks. For Beta 1 or 2, rerun the installer once. Log out and back in after upgrading to load the new widget.

DEBs and RPMs through Beta 4 need a one-time upgrade to enable the signed repository. On Debian or Ubuntu, [verify the Beta 10 DEB](../CONTRIBUTING.md#verify-a-download) and run `sudo apt install ./plasmapods_0.1.0.beta.10-1_amd64.deb` in the download directory. On Fedora, remove the old RPM and run the [installer](../README.md#install-or-update) to get the signed RPM. This keeps your preferences. Avoid installing the unsigned RPM from GitHub directly.

## System installation

When the installer offers a package, press **Enter** or **Y** to allow `sudo`, add the signed repository and start the service for your account. The installer never migrates an existing per-user install automatically.

Installing a repository-enabled DEB or RPM directly also enables its update repository. After a manual installation, [start the service for your account](#start-the-service-for-another-user). On Fedora, use the installer to get the signed RPM. The RPM attached to the GitHub release is unsigned. Fedora 45 can reject it with `rpm -i`, and DNF can skip signature checks for local files.

The repository tracks one recommended release, including prereleases. A refresh discovers new versions. Automatic installation depends on your system’s policy for third-party repositories. System packages do not enable the per-user update timer.

| System (x86-64 or ARM64) | Check and apply updates | Remove |
| --- | --- | --- |
| Debian 13 / Ubuntu 26.04 | `sudo apt update && sudo apt install --only-upgrade plasmapods` | `sudo apt purge plasmapods` |
| Fedora 45 / 44 (including Fedora Asahi Remix) | `sudo dnf upgrade --refresh plasmapods` | `sudo dnf remove plasmapods` |
| Arch and supported derivatives | `sudo pacman -Syu` | `sudo pacman -R plasmapods` |
| Arch (Git build) | `makepkg -si` in `packaging/arch` | `sudo pacman -R plasmapods-git` |

`apt update` refreshes the package lists. The second command in the Debian row installs the upgrade. On Arch, `-Syu` upgrades the whole system. Log out and back in after upgrading to reload both the service and the widget.

### Verify the signing key

The DEB and RPM include the public key and one repository under `https://plasmapods.github.io/packages/` on x86-64 or `https://plasmapods.github.io/packages/aarch64/` on ARM64. APT verifies the signed index and package checksums. DNF verifies the metadata and the RPM signature separately.

With the terminal installer on Fedora, compare each PlasmaPods key prompt with the fingerprint below. The installer also prints it when `gpg` is available. DNF can ask separately for the temporary repository, the RPM and the permanent repository. Type **y** at each matching key prompt and confirm the transaction. Pressing Enter at a DNF `[y/N]` prompt declines it. The fingerprint identifies the primary key. Its signing subkey is included in the same certificate.

```text
56D5 9FF2 5576 7B8C ADB5  9E69 8663 1200 AADE 5DAA
```

### Arch Linux and derivatives

On Arch Linux, Arch Linux ARM, CachyOS, EndeavourOS, Garuda, Manjaro and Manjaro ARM, the installer checks for Plasma 6.3 and glibc 2.39 or newer. It verifies the package checksum and detached signature before using `sudo`. Confirming with **Enter** or **Y** lets the installer locally sign the key above in Pacman’s system keyring. Pacman will trust that key for packages from any repository. Choose **n** for a per-user installation if you prefer to avoid this.

The first install uses `pacman -U` without refreshing the system databases. The installer appends the following entry to the end of `/etc/pacman.conf`, so existing repositories keep priority. On ARM64 the server URL ends in `/packages/aarch64/arch/`. Pacman requires signatures for the database and packages. Your next full upgrade with `sudo pacman -Syu`, `paru -Syu` or `yay -Syu` includes the new repository.

```ini
[plasmapods]
SigLevel = Required TrustedOnly
Server = https://plasmapods.github.io/packages/arch/
```

If Pacman cannot download or verify the PlasmaPods database, the entire system upgrade can stop. Retry `sudo pacman -Syu` after the repository is back online. For an urgent system upgrade, temporarily comment out all three lines above in `/etc/pacman.conf` and run `sudo pacman -Syu`. Restore those lines and repeat the full upgrade when the repository is available. Keep signature checks enabled.

The [Arch recipe](../packaging/arch/PKGBUILD) follows the upstream Git default branch. Review the recipe and source before building as a regular user with `base-devel` and Git. The VCS version comes from Cargo and the Git revision. To build a specific revision, append `#commit=<full commit ID>` to the Git URL in the recipe. Cargo fetches locked dependencies before the frozen build.

### Start the service for another user

Packages install the CLI and service in `/usr/bin`, the user unit in `/usr/lib/systemd/user`, and the Plasma widget and keyboard shortcut definitions under `/usr/share`. For a manual package install or an additional desktop user, start the service once in that account.

```sh
systemctl --user daemon-reload &&
systemctl --user enable plasmapods.service &&
systemctl --user restart plasmapods.service
```

Add **PlasmaPods** in System Tray Settings or Add Widgets. Log out and back in if Plasma still shows the old widget.

### Remove a system package

Disable proximity for each pair and wait for KWallet confirmation. Remove the widget in Plasma and run `systemctl --user disable --now plasmapods.service`. Use the remove command in the [system package table](#system-installation), then run `systemctl --user daemon-reload`. For a [per-user install](../README.md#uninstall), use the uninstaller instead.

After removing the Pacman package, remove the three-line entry above from `/etc/pacman.conf`. If you no longer use this key, run `sudo pacman-key --delete 56D59FF255767B8CADB59E6986631200AADE5DAA`.

## Troubleshoot updates

| Symptom | What to do |
| --- | --- |
| No package prompt | Check the selected release for [x86-64](../packaging/releases.sha256) or [ARM64](../packaging/aarch64/releases.sha256), your Plasma version and whether you already have a per-user install. Beta 4 always uses the per-user path. |
| No manual check button | System packages update through the package manager. Source builds require a rebuild. Older widgets may need a new release or a fresh login. |
| No check recorded | The widget reports the current systemd user session. Start a manual check or inspect the [user service log](#per-user-updates). |
| A per-user command, widget entry point (`main.qml`), keyboard shortcut file or update certificate is missing or empty, or a service or timer unit is missing | Rerun the [installer](../README.md#install-or-update). It restores these files from a verified release even when the version is current. If the timer file was missing, the repair keeps the existing login setting. Log out and back in to resume an enabled timer. For a Store installation it repairs the service and shortcuts. Reinstall the widget itself through the Store. |
| Masked systemd unit | An empty service or timer file or a link to `/dev/null` disables the unit. The installer leaves it alone. If this was accidental, remove the indicated mask and rerun the installer. |
| Update check delayed | The updater retries temporary network failures and missing or mismatched release signatures after 5, 15 and 60 minutes. To cancel a pending retry, run `systemctl --user stop plasmapods-update.service`. |
| Signature mismatch or repository unavailable | Wait for the Pages deployment and retry. Keep verification enabled. If the error persists, [report it privately](../SECURITY.md) with the version and distribution. |
| Updates paused | The maintainer has withdrawn the available downloads. Your installed version stays in place. |
| Fedora installed the RPM but could not refresh the repository | Run `sudo dnf --repo=plasmapods --refresh --setopt=plasmapods.skip_if_unavailable=0 makecache` and verify the [key fingerprint](#verify-the-signing-key) before confirming. |

## Build and verify the release files

Use a clean Debian 13 Git checkout on each native architecture (x86-64 and ARM64) with the [build and test dependencies](../README.md#requirements), Python 3.11+, GNU tar, `gpg`, `gpg-agent`, `gpgv`, `dpkg-dev`, `binutils`, `rpm`, `rpm2cpio`, `cpio`, `makepkg`, `pacman-package-manager`, `libarchive-tools` and `zstd`. Run from the repository root without elevated privileges.

```sh
./scripts/distribute &&
(cd target/dist && sha256sum --check SHA256SUMS)
```

The tarball includes both binaries, tracked source, lockfile, build scripts, license and notices. The native packages reuse those binaries and derive their version from Cargo. For DEB and RPM, a beta suffix such as `-beta.1` becomes `~beta.1` so it sorts before the stable release. Their download filenames use `.beta.1` because [GitHub renames special characters](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset). The [Arch binary package](../packaging/arch/release.PKGBUILD) uses `0.1.0beta.1` so `vercmp` orders it before `0.1.0`. Distribute the matching source archive alongside the packages.

Tests extract the tarball into a temporary home and exercise updates, removal and the demo on a private bus. Native tests inspect both variants of each package and stage the Arch Git recipe in separate temporary directories. The Arch packaging test uses the local binaries. Run `makepkg` on Arch to verify the full source build.

### Assemble one release

The [PlasmaPods workflow](../.github/workflows/check.yml) runs service checks, English and Italian widget tests and `./scripts/distribute` in parallel. The gate requires all four jobs on both x86-64 and ARM64. Run `./scripts/check` locally for the service and both widget languages. Each packaging job produces a tarball, six packages, the standalone widget, the Arch Git recipe and a checksum manifest. The `assemble` job verifies the exact files for each architecture and checks that the two widgets and recipes are byte-identical. It uploads one `plasmapods-release` artifact containing 16 files and their combined `SHA256SUMS`, then downloads it and compares the files byte for byte. In parallel, each repository test runner uses the same assembly script on the same two native artifacts to verify and combine the files locally.

Both architectures must pass the release gate. On a version tag the release job verifies the combined manifest, attests it and all 16 files, then publishes those same files. No rebuild takes place during publication.

To reproduce assembly, download the two native artifacts from the same workflow run into `target/plasmapods-linux-x86_64` and `target/plasmapods-linux-aarch64`. From the matching checkout, choose a new output directory.

```sh
./scripts/assemble-release target target/release-files
(cd target/release-files && sha256sum --strict --check SHA256SUMS)
```

To test the release on each native host, install Docker and the repository tools listed below. On ARM64, first run `./scripts/archlinux-arm-image` and `export ARCHLINUX_ARM_IMAGE=archlinuxarm:verified`. This [imports](https://docs.docker.com/reference/cli/docker/image/import/) the generic [Arch Linux ARM root filesystem](https://archlinuxarm.org/about/downloads) after verifying its signature against the distribution’s release key. The default `archlinux:base` image runs on x86-64 only.

```sh
archive=target/release-files/plasmapods-linux-$(uname -m).tar.gz
./scripts/distro-check fedora "$archive"
./scripts/distro-check arch "$archive"
bash tests/repositories.sh target/release-files
```

## Publish the signed repositories

Merge the [x86-64](../packaging/releases.sha256) and [ARM64](../packaging/aarch64/releases.sha256) promotions together on `main`. Older x86-64 updaters reject any additional architecture in their list. Both lists select the same release for APT, DNF and Pacman. ARM64 can stay empty until the first dual release.

A change to the x86-64 list triggers [Publish package repositories](../.github/workflows/publish-packages.yml). For an ARM64-only change, run that workflow manually on `main`. Creating a tag alone does not publish packages.

The publisher checks both lists against `main` before signing and again before pushing. For each architecture it verifies the archive digest, public key and all six package checksums. It publishes the signed list's detached signature beside the repositories as `releases.sha256.sig`, even for an empty list. It also signs both Arch packages and both Pacman indexes. Signing changes the repository RPM digest. The GitHub release assets stay unchanged.

After the push, the workflow downloads the version, indexes, signatures and packages from Pages and compares them with the files it just published. Allow up to 15 minutes for this step. If it fails, check the website’s Pages deployment and the last path in the log. The push may already be live. To retry, run **Publish package repositories** from the Actions tab on `main`.

To withdraw all packages, empty both lists in the same PR. The workflow publishes signed empty indexes and sets the version to `paused`. Already installed packages stay in place. Signed indexes have no expiry, so a stale mirror can keep offering an older signed version.

### Signing and site access

The `package-publishing` GitHub environment allows deployments only from the `main` branch. Keep administrator bypass disabled. Review changes to the publishing workflow and [publisher](../scripts/publish-packages) as carefully as changes to the release list.

- `PACKAGE_SIGNING_SUBKEY` contains an ASCII-armored GnuPG signing subkey. Keep the primary private key and revocation certificate off GitHub. Include the public subkey in [the certificate](../packaging/repository.asc) before tagging a release. When the certificate changes, update the binary certificate digest in [the installer](../scripts/get). Keep a signing key trusted by existing installations available during key rotation.
- `SITE_DEPLOY_KEY` is an SSH deploy key with write access only to `PlasmaPods/plasmapods.github.io`. The publisher updates `docs/packages` on `gh-pages`. The workflow pins [GitHub’s Ed25519 host key](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints).

For a local rehearsal with the matching signing key, GitHub CLI, GnuPG, `apt-utils`, `createrepo-c`, `rpmsign` and `repo-add`, run `./scripts/publish-packages`. This writes signed indexes to `target/packages`. The `--publish` option also pushes to the live website and requires SSH write access.

The release gate tests signed upgrades on Debian 13, Ubuntu 26.04, Fedora 45, Fedora 44 and Arch Linux (Arch Linux ARM on AArch64). It also checks fresh Fedora 45 and Arch installations, rejection of an invalid Pacman index signature and package withdrawal. Both runners use the [combined release](#assemble-one-release) with temporary keys, simulated desktop dependencies and isolated package databases. The tests cover the existing x86-64 promotion with ARM64 paused, both architectures live and both withdrawn.
