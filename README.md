# ![PlasmaPods](docs/branding/banner.svg)

**English** · [Italiano](README.it.md) · [Install](#install-or-update) · [Try the demo](#try-it-without-installing) · [User guide](docs/guide.md) · [Compatibility](docs/compatibility.md)

[![Download PlasmaPods for Linux](docs/branding/download-en.svg)](https://github.com/Lucenx9/PlasmaPods/releases)
[![Automated checks](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml/badge.svg)](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml)
[![KDE Plasma 6.3+](docs/branding/plasma.svg)](#requirements)
[![AGPL-3.0-only](docs/branding/license.svg)](LICENSE)

Check the battery level of each AirPod and the case, switch noise control modes, and adjust volume from your **KDE Plasma 6 panel**. The full Linux x86-64 packages include the widget and its Rust service.

**Public beta.** AirPods Pro 2 are the reference model. The screenshots use simulated devices. No model has passed the full hardware checklist yet.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/panel.png">
    <img width="340" src="docs/images/demo-en.gif" alt="AirPods Pro 2 demo switching between Adaptive, ANC and Transparency, then lowering the volume">
  </picture>
  <img width="330" src="docs/images/settings.png" alt="AirPods Settings with individual battery levels, listening profiles and device controls">
</p>

## Install or update

**Recommended for Linux x86-64** · Install the widget and Rust service together in your home directory. Daily updates are on by default. If you already use a system package, keep using [that method](docs/packaging.md#system-installation).

Check the [requirements](#requirements). You need `curl` and Python 3. Run this as your desktop user without `sudo`. No GitHub account is required.

```sh
curl -fsSL https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/scripts/get | bash
```

The [script](scripts/get) checks the downloaded archive against the [SHA-256 digest approved on main](https://github.com/Lucenx9/PlasmaPods/blob/main/packaging/releases.sha256) before extracting it. On beta 2, run this once to switch to login-free updates. From beta 3 onwards the same command checks for updates.

<details>
<summary>Install manually or without automatic updates</summary>

Download `plasmapods-linux-x86_64.tar.gz` from the [release](https://github.com/Lucenx9/PlasmaPods/releases) named on the [first line of the approved list](https://github.com/Lucenx9/PlasmaPods/blob/main/packaging/releases.sha256). From a directory containing only that file, run `sha256sum plasmapods-linux-x86_64.tar.gz`. Proceed only if the result matches the digest for that version.

```sh
tar -xzf plasmapods-linux-x86_64.tar.gz &&
cd plasmapods &&
./scripts/install --prebuilt
```

To install without automatic updates, append `--no-auto-update` to the last command.

</details>

[Check now, disable or resume updates](docs/guide.md#updates).

Pair your AirPods in Plasma and close LibrePods or any other app using the control channel. Add **PlasmaPods** once in **System Tray Settings** or **Add Widgets**.

**Debian 13, Fedora and Arch** · [System packages](docs/packaging.md#system-installation) also include the widget. Update them through your package manager. Files downloaded from GitHub do not configure a package repository.

## Requirements

Use Plasma 6.3 or later with Kirigami, Qt Quick Controls, Qt SVG, the Plasma workspace D-Bus QML module, BlueZ, and a systemd user session.

Volume control requires PipeWire Pulse and `pactl` with JSON support. Alerts use `notify-send`.

<details>
<summary>Build from source and install demo dependencies</summary>

To build, install Git, Rust with Cargo, a C compiler and linker, pkg-config, and libdbus headers. The demo also needs `plasmawindowed`.

Run `./scripts/install` from the source directory as your regular user and follow the printed service instructions. Rebuild from newer sources to update.

Debian 13 with KDE and Rust

```sh
sudo apt install git build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

</details>

## Try it without installing

Install the [build and demo dependencies](#requirements), then run these commands in a Plasma session.

```sh
git clone --depth 1 https://github.com/Lucenx9/PlasmaPods.git
cd PlasmaPods
./scripts/demo
```

Select **ANC**, then **Adaptive** to reveal the noise slider. The demo uses a private session bus, leaves Bluetooth and system volume alone, and discards preferences on exit. [Try other models](docs/guide.md#demo).

## Using PlasmaPods

- [Set up listening profiles and playback](docs/guide.md#listening-profiles)
- [Configure battery alerts and history](docs/guide.md#battery)
- [Enable proximity and the case popup](docs/guide.md#proximity-and-connection)
- [Run diagnostics](docs/guide.md#cli) or [report a hardware result](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml)

## Uninstall

Disable proximity for each pair and wait for KWallet to confirm removal. Remove the widget from Plasma. For a user installation, run these commands from the source or extracted archive.

```sh
systemctl --user disable --now plasmapods.service &&
./scripts/uninstall &&
systemctl --user daemon-reload
```

This keeps [preferences and battery history](docs/guide.md#stored-data). For system packages, use your [package manager](docs/packaging.md#system-installation).

---

[Contribute](CONTRIBUTING.md) · [Report a security issue privately](SECURITY.md) · [Protocol credits](NOTICE) · [License](LICENSE)

AirPods is a trademark of Apple Inc. PlasmaPods is independent of Apple and KDE.
