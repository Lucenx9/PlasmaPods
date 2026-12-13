# Installing and packaging PlasmaPods

Choose one installation method. A copy in your home directory can shadow the system package. Remove the old installation before switching methods. Updates within the same method keep preferences and history.

## User installation

Follow the [English](../README.md#install-or-update) or [Italian](../README.it.md) guide. Run the scripts as your desktop user. For a downloaded tarball, [verify its checksum and build provenance](../CONTRIBUTING.md#releases) before extracting it. Run `./scripts/doctor --prebuilt` inside the extracted folder. For a source build, run `./scripts/doctor`. The installer runs the same checks automatically.

The prebuilt installer starts the service and enables [daily updates](guide.md#updates) on first install. For an offline install of an already verified archive, use `./scripts/install --prebuilt --no-auto-update`. A source build installs files only. Run the printed commands to activate it and rebuild manually for updates.

The doctor checks cover the installation files, required commands and either build dependencies or shared libraries for the two executables. They do not connect to your session, Bluetooth or audio server. Check the QML modules and Plasma version listed in the README separately.

The installer replaces the whole widget directory, including old files. Keep local customizations outside it. Both scripts refuse symlinks at installation destinations. If they report an unsafe destination, inspect the path before moving or restoring it.

## System installation

Download a [release](https://github.com/Lucenx9/PlasmaPods/releases) matching your distribution and architecture and [verify it](../CONTRIBUTING.md#verify-a-download). Repeat for each update. Local packages do not add a package repository or install the per-user updater. From a directory containing only the selected build, run one of these commands.

| System | Install or update | Remove |
| --- | --- | --- |
| Debian 13 x86-64 | `sudo apt install ./plasmapods_*_amd64.deb` | `sudo apt remove plasmapods` |
| Fedora x86-64 | `sudo dnf install ./plasmapods-*.x86_64.rpm` | `sudo dnf remove plasmapods` |
| Arch x86-64 | `makepkg -si` in `packaging/arch` | `sudo pacman -R plasmapods-git` |

The [Arch recipe](../packaging/arch/PKGBUILD) follows the upstream Git default branch. Review the recipe and source before building as a regular user with `base-devel` and Git. The VCS version comes from Cargo and the Git revision. To build a specific revision, append `#commit=<full commit ID>` to the Git URL in the recipe. Cargo fetches locked dependencies before the frozen build.

Packages install the CLI and service in `/usr/bin`, the user unit in `/usr/lib/systemd/user`, and the Plasma widget and keyboard shortcut definitions under `/usr/share`. Each desktop user starts or updates the service separately.

```sh
systemctl --user daemon-reload &&
systemctl --user enable plasmapods.service &&
systemctl --user restart plasmapods.service
```

Add **PlasmaPods** in System Tray Settings or Add Widgets. Log out and back in if Plasma still shows the old widget.

Before removal, disable proximity for each pair and wait for KWallet confirmation. Remove the widget in Plasma and run `systemctl --user disable --now plasmapods.service`. Use the remove command above for system packages or `./scripts/uninstall` for a user installation. Finish with `systemctl --user daemon-reload`. See [Uninstall](../README.md#uninstall) for optional removal of preferences and battery history.

## Build and verify the release files

Use a clean x86-64 Debian 13 Git checkout with the [build and test dependencies](../README.md#requirements), Python 3.11+, GNU tar, `dpkg-dev`, `binutils`, `rpm`, `rpm2cpio` and `cpio`. Run from the repository root without elevated privileges.

```sh
./scripts/distribute &&
(cd target/dist && sha256sum --check SHA256SUMS)
```

The tarball includes both binaries, tracked source, lockfile, build scripts, license and notices. The native packages reuse those binaries and derive their version from Cargo. A beta suffix such as `-beta.1` becomes `~beta.1` so it sorts before the stable release. The download filenames use `.beta.1` because [GitHub renames special characters](https://docs.github.com/en/rest/releases/assets#upload-a-release-asset). Distribute the matching source archive alongside the packages.

Tests extract the tarball into a temporary home and exercise updates, removal and the demo on a private bus. Native tests inspect both packages and stage the Arch recipe in separate temporary directories. The Arch packaging test uses the local binaries. Run `makepkg` on Arch to verify the full source build.
