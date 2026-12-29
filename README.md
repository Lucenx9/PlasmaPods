# PlasmaPods

AirPods battery levels, noise control and volume in your KDE Plasma panel.

<p align="center">
  <img width="330" src="docs/images/panel.png" alt="AirPods Pro 2 battery levels, listening modes, Auto Pause and volume in the Plasma panel">
  <img width="330" src="docs/images/settings.png" alt="AirPods Settings with playback, device controls, battery history and About and updates">
  <br>
  <em>Beta 7 with simulated AirPods Pro 2 readings.</em>
</p>

**Public beta.** Features vary by model and firmware. No model has passed the full hardware checklist yet. [Check your model](docs/compatibility.md) or [report your results](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml).

## Features

- Battery levels for the buds and case, or for Max headphones, with optional battery history.
- A card with the battery levels when your AirPods [connect](docs/compatibility.md#connection-card).
- Listening modes, Auto Pause and volume from the panel.
- [Keyboard shortcuts](docs/compatibility.md#keyboard-shortcuts) for listening modes, Conversation Awareness and connecting.
- [Device controls](docs/compatibility.md#hardware-controls) such as press actions, call controls and tone volume, depending on the model.
- Optional [nearby auto-connect](docs/compatibility.md#nearby-auto-connect) when you open the case or put your AirPods on.
- An experimental [HD microphone](docs/microphone.md) designed to keep stereo playback. For a new compatible pair, PlasmaPods offers HD automatically and asks to make it the default input. On AirPods 1–3, Pro 1 and Max 1 you can [test compatibility for one connection](docs/microphone.md#try-hd-on-older-airpods).
- Verified updates from the widget or your package manager.

<p align="center">
  <img width="480" src="docs/images/battery-history.png" alt="Battery history chart showing both AirPods recharging as the case level drops. At 11:20 the left AirPod has 26%, the right 44% and the case 75%.">
  <br>
  <em>Battery history in Beta 7 with simulated AirPods Pro 2 readings.</em>
</p>

## Quick start

```sh
curl -fsSL https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/scripts/get | bash
```

Run the [installer](scripts/get) as your desktop user on **64-bit Linux with KDE Plasma 6.3 or later**. Start without `sudo`. You need `curl`, Python 3 and either `gpgv` or `sqv`.

The same command detects x86-64 and ARM64 (AArch64). Beta 8 downloads are x86-64 only. ARM64 downloads become available when the [ARM64 release list](packaging/aarch64/releases.sha256) has an entry. Until then, [build from source](docs/packaging.md#user-installation) on ARM64.

Prefer to install without a terminal? [Get PlasmaPods on the KDE Store](https://store.kde.org/p/2384657/) and [finish setup in Plasma](#install-from-plasma).

Then pair your AirPods in Plasma, close other apps using the AirPods control channel, and add **PlasmaPods** in **System Tray Settings** or **Add Widgets**.

When disconnected, click a pair’s name to connect. Open the three-dot menu beside it to disable proximity or choose **Forget pair…**. Forgetting a pair deletes its local data and leaves Bluetooth pairing intact.

On a new setup, the panel offers [**Set up**](docs/images/setup-en.png) when your AirPods connect. The page gathers a few options that start off, such as auto-connect. You can skip it and change them later in **AirPods Settings**.

## Install or update

**[Beta 8](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.8)** adds keyboard shortcuts, shows a battery card when your AirPods connect, and offers a setup guide for new installations. [See what changed](CHANGELOG.md). Using Beta 4 or earlier? [Check the upgrade steps](docs/packaging.md#upgrading-from-an-older-beta) for your installation.

On a fresh install, if the installer asks `[Y/n]`, choose how to receive updates.

| Choice | What happens |
| --- | --- |
| **Enter** or **Y** | Install a system package with `sudo` and add a signed repository. Your package manager handles updates according to your system settings. |
| **n** | Install for your account without `sudo`. A systemd user timer checks daily and installs verified updates. |

The installer offers APT on Debian and Ubuntu, DNF on Fedora and Pacman on [Arch Linux, Arch Linux ARM and supported derivatives](docs/packaging.md#arch-linux-and-derivatives). On Fedora, verify the [key fingerprint](docs/packaging.md#verify-the-signing-key) and answer **y** at DNF’s confirmation prompts. Pacman trusts the signing key system-wide. Other distributions and Fedora Atomic use the per-user installer. To choose it explicitly, replace `| bash` with `| bash -s -- --user`. Existing per-user installations keep their update method.

### Install from Plasma

1. Install [PlasmaPods from the KDE Store](https://store.kde.org/p/2384657/).
2. In Plasma, open **Add Widgets** and add **PlasmaPods** to your panel.
3. Open the [standalone widget](docs/packaging.md#kde-store-widget) and choose the suggested package manager or **Only for me**. The widget installs and starts the service.

To install from a local file instead, download `plasmapods.plasmoid` from the [Beta 8 release](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.8), [verify it](CONTRIBUTING.md#verify-a-download) and choose **Install Widget From Local File** in Plasma. Continue with step 2.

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

## Documentation

- [Compatibility](docs/compatibility.md): supported models, controls and test status.
- [Installing and packaging](docs/packaging.md): installation methods, updates and troubleshooting.
- [HD microphone](docs/microphone.md): setup, supported models and diagnostics.
- [Glossary](GLOSSARY.md): terms used in the code and documentation.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). [Report security issues privately](SECURITY.md). Protocol credits are in [NOTICE](NOTICE).

## License

PlasmaPods is licensed under the [GNU Affero General Public License v3.0 only](LICENSE).

AirPods is a trademark of Apple Inc. PlasmaPods is independent of Apple and KDE.
