# ![PlasmaPods](docs/branding/banner.svg)

**English** · [Italiano](README.it.md) · [Try the demo](#try-it-without-installing) · [Install](#install-or-update) · [User guide](docs/guide.md) · [Compatibility](docs/compatibility.md)

[![Automated checks](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml/badge.svg)](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml)
[![KDE Plasma 6.3+](docs/branding/plasma.svg)](#requirements)
[![AGPL-3.0-only](docs/branding/license.svg)](LICENSE)

Check the battery level of each AirPod and the case, switch noise control modes, and adjust volume from your **KDE Plasma 6 panel**. PlasmaPods connects a QML widget to your AirPods through a Rust service.

**Experimental.** AirPods Pro 2 are the reference model. The screenshots use simulated devices. No model has passed the full hardware checklist yet.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/panel.png">
    <img width="340" src="docs/images/demo-en.gif" alt="AirPods Pro 2 demo switching between Adaptive, ANC and Transparency, then lowering the volume">
  </picture>
  <img width="330" src="docs/images/settings.png" alt="AirPods Settings with individual battery levels, listening profiles and device controls">
</p>

## Try it without installing

Install the [requirements](#requirements), then run these commands in a Plasma session.

```sh
git clone https://github.com/Lucenx9/PlasmaPods.git
cd PlasmaPods
./scripts/demo
```

Select **ANC**, then **Adaptive** to reveal the noise slider. The demo uses a private session bus, leaves Bluetooth and system volume alone, and discards preferences on exit. [Try other models](docs/guide.md#demo).

## Requirements

Use Plasma 6.3 or later with Kirigami, Qt Quick Controls, Qt SVG, the Plasma workspace D-Bus QML module, BlueZ, and a systemd user session.

To build, install Git, Rust with Cargo, a C compiler and linker, pkg-config, and libdbus headers. The demo also needs `plasmawindowed`.

Volume control requires PipeWire Pulse and `pactl` with JSON support. Alerts use `notify-send`.

<details>
<summary>Debian 13 dependencies with KDE and Rust installed</summary>

```sh
sudo apt install git build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

</details>

## Install or update

Choose one method. For a [prebuilt archive](docs/guide.md#installation) or [system package](docs/packaging.md), follow the linked instructions.

**From source** · Pair your AirPods in Plasma’s Bluetooth settings. Close LibrePods or any other app using the control channel. From the source directory, run these commands as your regular user.

```sh
./scripts/install &&
systemctl --user daemon-reload &&
systemctl --user reenable plasmapods.service &&
systemctl --user restart plasmapods.service
```

Add **PlasmaPods** in **System Tray Settings** or **Add Widgets**. Choose one location. To update, repeat the commands from the new source directory. If the old widget persists, log out and back in.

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
