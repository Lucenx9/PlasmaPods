# PlasmaPods

AirPods battery levels, noise control and volume in your KDE Plasma panel.

[Install Beta 10](#install-or-update) · [Check your model][models] · [Try the demo](CONTRIBUTING.md#run-the-widget-locally) · [Changelog](CHANGELOG.md)

<p align="center">
  <img width="320" src="docs/images/panel.png" alt="AirPods Pro 2 battery levels for each earbud and the case, with noise control and volume below">
  <img width="320" src="docs/images/battery-history.png" alt="Battery history showing both AirPods recharging as the case battery drops. At 11:40 the left AirPod has 22%, the right 47% and the case 77%.">
  <br>
  <em>Beta 10 with simulated AirPods Pro 2 readings.</em>
</p>

## Install or update

[Beta 10][release] runs on **x86-64 and ARM64 Linux with KDE Plasma 6.3 or later**. Controls vary by [model][models] and firmware. No model has passed the full hardware checklist yet.

**New in Beta 10** — Scroll on the panel icon to change the volume. Middle-click to cycle listening modes or mute on models without noise control. With Conversation Awareness on, PlasmaPods now lowers media volume while you speak unless you have saved settings. Choose **Unchanged** under **During conversations** to turn this off.

**HD microphone** — PlasmaPods enables the [HD microphone][beta-mic] automatically for new compatible pairs and asks the system to make it the default input. Apps using the default input may record from your AirPods. Upgrades keep saved choices, including off.

Choose one method below. Both need `curl`, Python 3 and either `gpgv` or `sqv`. Already installed? [Check for updates](#check-for-updates).

### Install from Plasma

1. Get [PlasmaPods from the KDE Store](https://store.kde.org/p/2384657/) or [install the widget from a local file](docs/packaging.md#kde-store-widget). On ARM64, use the Beta 9 widget or later.
2. Open **Add Widgets** and add **PlasmaPods** to your panel.
3. Open the widget and install the service with the suggested package manager. For a per-user install without administrator access, choose **Only for me → Install for me**.

### Install from a terminal

Run the [installer](scripts/get) as your desktop user, without `sudo`. It installs the widget and service together.

```sh
curl -fsSL https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/scripts/get | bash
```

If prompted with `[Y/n]`, press **Enter** to install a system package with `sudo` and add a signed repository. Choose **n** for a per-user install. To skip the prompt and install for your account only, replace `| bash` with `| bash -s -- --user`.

On Fedora, [verify the key fingerprint](docs/packaging.md#verify-the-signing-key) before confirming with **y**. [Pacman](docs/packaging.md#arch-linux-and-derivatives) trusts the key system-wide.

Add **PlasmaPods** in **System Tray Settings** or **Add Widgets**.

## Quick start

1. Pair and connect your AirPods in Plasma’s Bluetooth settings.
2. Open PlasmaPods. You’ll see separate battery levels for each AirPod and the case when available. AirPods Max show a single level.
3. If you want PlasmaPods to connect when you open the case, choose [**Set up**](docs/images/setup-en.png). Turn on **Show nearby AirPods**, then **Connect automatically when nearby**. This saves the pair’s proximity keys in KWallet.

If you see **AirPods controls unavailable**, close other apps that control your AirPods and choose **Retry**.

## Features

- Check battery levels [when you connect](docs/images/connection-card-en.png). Turn on **Save battery history** to track battery use locally.
- Take out an AirPod to pause playback with [Auto Pause](docs/compatibility.md#auto-pause).
- Save a listening profile with noise cancellation on. Assign it to your music player so it applies when the app plays through your AirPods.
- Switch listening modes with a [long press](docs/compatibility.md#hardware-controls) or a [keyboard shortcut](docs/compatibility.md#keyboard-shortcuts).
- Keep stereo playback during calls with the experimental [HD microphone][beta-mic].

## Check for updates

Find your version and update method under **AirPods Settings → About and updates**. When disconnected, open **About and updates** directly.

Update the **KDE Store** widget through the Store. For a local install, use the new `plasmapods.plasmoid` from [Releases](https://github.com/Lucenx9/PlasmaPods/releases). In both cases, update the service separately.

| Installation | How to update |
| --- | --- |
| System package | [Use APT, DNF or Pacman](docs/packaging.md#system-installation) with `plasmapods` for the full package or `plasmapods-service` for the service alone. |
| Per-user install | [Daily checks](docs/packaging.md#per-user-updates) install verified updates. Choose **Check for updates** to run one now. |
| Source build | Rebuild from the updated source and restart the service. |

Log out and back in to reload the widget. See [upgrades from Beta 4 or earlier](docs/packaging.md#upgrading-from-an-older-beta) or [troubleshooting](docs/packaging.md#troubleshoot-updates).

## Requirements

- **Desktop** — KDE Plasma 6.3 or later, Kirigami, Qt Quick Controls, Qt SVG and the Plasma workspace D-Bus QML module. Store setup also needs the Plasma5Support executable engine.
- **Services** — BlueZ and a systemd user session. Volume control uses PipeWire Pulse and `pactl` with JSON support. Alerts use `notify-send`.
- **[Build from source](docs/packaging.md#user-installation)** — Git, Rust with Cargo, a C compiler and linker, pkg-config and libdbus headers. Run `./scripts/install` from the checkout and follow the printed instructions.

## Uninstall

Turn off **Show nearby AirPods** for each pair and wait for KWallet to confirm key removal. Remove the widget from Plasma, then remove the service. Your preferences and battery history stay on disk.

[Remove the system package](docs/packaging.md#remove-a-system-package) or, for a **per-user install**, run these commands from the source directory or extracted release archive.

```sh
systemctl --user disable --now plasmapods.service &&
./scripts/uninstall &&
systemctl --user daemon-reload
```

## Documentation

- **Beta 10** — [Models and controls][models] · [HD microphone setup][beta-mic]
- **Development version** — [Models and controls](docs/compatibility.md) · [HD microphone](docs/microphone.md) · [Unreleased changes](CHANGELOG.md#unreleased)
- [Installing and packaging](docs/packaging.md) · [Glossary](GLOSSARY.md)

## Contributing

[Report a bug](https://github.com/Lucenx9/PlasmaPods/issues/new?template=bug.yml) or [share hardware results](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml). [Report security issues privately](SECURITY.md).

See the [contribution guide](CONTRIBUTING.md) and [Code of Conduct](CODE_OF_CONDUCT.md).

## License

[GNU Affero General Public License v3.0 only](LICENSE). See [NOTICE](NOTICE) for protocol credits.

AirPods is a trademark of Apple Inc. PlasmaPods is independent of Apple and KDE.

[release]: https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.10
[models]: https://github.com/Lucenx9/PlasmaPods/blob/v0.1.0-beta.10/docs/compatibility.md
[beta-mic]: https://github.com/Lucenx9/PlasmaPods/blob/v0.1.0-beta.10/docs/microphone.md#try-it
