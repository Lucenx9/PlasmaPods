# PlasmaPods

```sh
curl -fsSL https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/scripts/get | bash
```

Run the [installer](scripts/get) as your desktop user on **Linux x86-64 with KDE Plasma 6.3 or later**. Start without `sudo`. You need `curl`, Python 3 and either `gpgv` or `sqv`.

Prefer to install without a terminal? [Get PlasmaPods on the KDE Store](https://store.kde.org/p/2384657/) and [finish setup in Plasma](#install-from-plasma).

PlasmaPods puts AirPods battery levels, noise control and volume in your Plasma panel. Pair your AirPods in Plasma, close other apps using the AirPods control channel, then add **PlasmaPods** in **System Tray Settings** or **Add Widgets**.

<p align="center">
  <img width="330" src="docs/images/panel.png" alt="AirPods Pro 2 battery levels, listening modes, Auto Pause and volume in the Plasma panel">
  <img width="330" src="docs/images/settings.png" alt="AirPods Settings with playback, device controls, battery history and About and updates">
  <br>
  <em>Current development build with simulated AirPods Pro 2 readings.</em>
</p>

**Public beta.** Features vary by model and firmware. No model has passed the full hardware checklist yet. [Check your model](docs/compatibility.md) or [report your results](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml).

## Install or update

**[Beta 5](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.5)** adds signed package repositories and an update page in the widget. Already using Beta 4? [Check the upgrade steps](docs/packaging.md#upgrading-from-an-older-beta) for your installation.

On a fresh install, if the installer asks `[Y/n]`, choose how to receive updates.

| Choice | What happens |
| --- | --- |
| **Enter** or **Y** | Install a system package with `sudo` and add a signed repository. Your package manager handles updates according to your system settings. |
| **n** | Install for your account without `sudo`. A systemd user timer checks daily and installs verified updates. |

The installer offers APT on Debian and Ubuntu, DNF on Fedora and Pacman on [supported Arch systems](docs/packaging.md#arch-linux-and-derivatives). On Fedora, verify the [key fingerprint](docs/packaging.md#verify-the-signing-key) and answer **y** at DNF’s confirmation prompts. Pacman trusts the signing key system-wide. Other distributions and Fedora Atomic use the per-user installer. To choose it explicitly, replace `| bash` with `| bash -s -- --user`. Existing per-user installations keep their update method.

### Install from Plasma

1. Install [PlasmaPods from the KDE Store](https://store.kde.org/p/2384657/).
2. In Plasma, open **Add Widgets** and add **PlasmaPods** to your panel.
3. Open the [standalone widget](docs/packaging.md#kde-store-widget) and choose the suggested package manager or **Only for me**. The widget installs and starts the service.

To install from a local file instead, download `plasmapods.plasmoid` from the [Beta 5 release](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.5), [verify it](CONTRIBUTING.md#verify-a-download) and choose **Install Widget From Local File** in Plasma. Continue with step 2.

The full package and the terminal installer already include a widget. Use only one installation method.

### Check for updates

Open **AirPods Settings → About and updates** to find the running version and update method. When your AirPods are disconnected, open **About and updates** directly from the widget.

- **Per-user install** — **Check for updates** installs a newer verified version if available, even when [daily checks are disabled](docs/packaging.md#per-user-updates).
- **System package** — Use the [update command for your distribution](docs/packaging.md#system-installation). On Arch, `paru -Syu` and `yay -Syu` also work through the Pacman repository.
- **Source build** — Rebuild from the updated source and restart the service.

Log out and back in after upgrading to reload the widget. See [troubleshooting](docs/packaging.md#troubleshoot-updates) if a check fails or the version stays unchanged.

## Requirements

- **Desktop** — KDE Plasma 6.3 or later, Kirigami, Qt Quick Controls, Qt SVG and the Plasma workspace D-Bus QML module.
- **Services** — BlueZ and a systemd user session. Volume control uses PipeWire Pulse and `pactl` with JSON support. Alerts use `notify-send`.
- **Building from source** — Git, Rust with Cargo, a C compiler and linker, pkg-config and libdbus headers. See the [build instructions](docs/packaging.md#user-installation).

## Uninstall

Disable proximity for each pair and wait for KWallet to confirm removal. Remove the widget from Plasma. Your preferences and battery history stay on disk.

For a **system package**, follow the [package removal instructions](docs/packaging.md#remove-a-system-package). For a **per-user install**, run these commands from the source directory or extracted release archive.

```sh
systemctl --user disable --now plasmapods.service &&
./scripts/uninstall &&
systemctl --user daemon-reload
```

[Contribute](CONTRIBUTING.md) · [Report a security issue privately](SECURITY.md) · [Protocol credits](NOTICE) · [License](LICENSE)

AirPods is a trademark of Apple Inc. PlasmaPods is independent of Apple and KDE.
