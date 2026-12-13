# ![PlasmaPods](docs/branding/banner.svg)

**English** · [Italiano](README.it.md) · [Install](#install-or-update) · [Try the demo](#try-it-without-installing) · [User guide](docs/guide.md) · [Compatibility](docs/compatibility.md)

[![Download PlasmaPods 0.1.0-beta.1](docs/branding/download-en.svg)](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1)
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

**No compiler required** · Check the [requirements](#requirements) and download [plasmapods-linux-x86_64.tar.gz](https://github.com/Lucenx9/PlasmaPods/releases/download/v0.1.0-beta.1/plasmapods-linux-x86_64.tar.gz) and [SHA256SUMS](https://github.com/Lucenx9/PlasmaPods/releases/download/v0.1.0-beta.1/SHA256SUMS) into an empty folder. [Verify the build provenance](CONTRIBUTING.md#verify-a-download), then check the SHA-256 checksum and install from that folder as your regular user.

```sh
sha256sum --check --ignore-missing SHA256SUMS &&
tar -xzf plasmapods-linux-x86_64.tar.gz &&
cd plasmapods &&
./scripts/install --prebuilt &&
systemctl --user daemon-reload &&
systemctl --user reenable plasmapods.service &&
systemctl --user restart plasmapods.service
```

**System packages** · Alternatively, choose the [Debian 13 `.deb` or Fedora `.rpm`](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1). [Check the package](CONTRIBUTING.md#verify-a-download) before installing. The Arch `PKGBUILD` tracks the development branch. See the [package guide](docs/packaging.md#system-installation) to pin the beta and start the service.

**Widget only** · Use [PlasmaPods-0.1.0-beta.1.plasmoid](https://github.com/Lucenx9/PlasmaPods/releases/download/v0.1.0-beta.1/PlasmaPods-0.1.0-beta.1.plasmoid) only if you already have the PlasmaPods 0.1.0-beta.1 Rust service and need the widget. [Check the separate SHA-256 checksum under “Widget only” in the release notes](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1), then run `kpackagetool6 -t Plasma/Applet -i PlasmaPods-0.1.0-beta.1.plasmoid` from the download folder.

Pair your AirPods in Plasma and close LibrePods or any other app using the control channel. Add **PlasmaPods** in **System Tray Settings** or **Add Widgets**. Use the same method to update. If the old widget persists, log out and back in.

## Requirements

Use Plasma 6.3 or later with Kirigami, Qt Quick Controls, Qt SVG, the Plasma workspace D-Bus QML module, BlueZ, and a systemd user session.

Volume control requires PipeWire Pulse and `pactl` with JSON support. Alerts use `notify-send`.

<details>
<summary>Build from source and install demo dependencies</summary>

To build, install Git, Rust with Cargo, a C compiler and linker, pkg-config, and libdbus headers. The demo also needs `plasmawindowed`.

From the source directory, run the installation commands above as your regular user, starting at `./scripts/install` and omitting `--prebuilt`.

Debian 13 with KDE and Rust

```sh
sudo apt install git build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

</details>

## Try it without installing

Install the [build and demo dependencies](#requirements), then run these commands in a Plasma session.

```sh
git clone --branch v0.1.0-beta.1 --depth 1 https://github.com/Lucenx9/PlasmaPods.git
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
