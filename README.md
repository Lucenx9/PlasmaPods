# PlasmaPods

**We're still very early in development.** Expect bugs, missing readings and controls that may do nothing on your AirPods. No model has passed the full [hardware checklist](docs/compatibility.md#verify-a-model) yet.

PlasmaPods is an experiment in bringing AirPods battery levels, noise control and volume to the KDE Plasma 6 panel. We're starting with AirPods Pro 2. If you try it on a real pair, [tell us what worked and what didn't](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml).

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/panel.png">
    <img width="340" src="docs/images/demo-en.gif" alt="AirPods Pro 2 demo switching between Adaptive, ANC and Transparency, then lowering the volume">
  </picture>
  <img width="330" src="docs/images/settings.png" alt="AirPods Settings showing simulated battery levels, playback options and device controls">
  <br>
  <em>Panel and settings with simulated AirPods Pro 2.</em>
</p>

## Try it without installing

The demo uses simulated AirPods on a private D-Bus session. It leaves Bluetooth and system volume alone and discards changes when you close it.

After installing the [build requirements](#requirements), run this in a Plasma session.

```sh
git clone --depth 1 https://github.com/Lucenx9/PlasmaPods.git
cd PlasmaPods
./scripts/demo
```

## Requirements

You'll need Plasma 6.3 or later, Kirigami, Qt Quick Controls, Qt SVG, the Plasma workspace D-Bus QML module, BlueZ and a systemd user session. Volume control uses PipeWire Pulse and `pactl` with JSON support. Alerts use `notify-send`.

To build from source, install Git, Rust with Cargo, a C compiler and linker, pkg-config and libdbus headers. The demo also needs `plasmawindowed`.

## Install or update

On Linux x86-64, run the [installer](scripts/get) as your desktop user. You'll need `curl`, Python 3 and either `gpgv` or `sqv` to verify signed releases.

```sh
curl -fsSL https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/scripts/get | bash
```

On a new installation with Plasma 6.3 or later, press **Enter** or **Y** at `[Y/n]` to install system-wide with `sudo` and enable the signed update repository. The installer offers APT on Debian and Ubuntu, DNF on Fedora, and Pacman on Arch Linux, CachyOS, EndeavourOS, Garuda and Manjaro. Your package manager offers updates according to your system settings.

On Arch and supported derivatives, the installer [adds the signing key to Pacman's system-wide keyring](docs/packaging.md#system-installation). Update with `sudo pacman -Syu`, `paru -Syu` or `yay -Syu`. No AUR account is needed.

Choose **n** for a per-user installation without `sudo`, or replace `| bash` with `| bash -s -- --user`. Other distributions, Fedora Atomic desktops and noninteractive installs use this method by default. It checks for updates daily with systemd. Existing per-user installations keep their update method. Releases through Beta 4 only support this method in the installer.

Pair your AirPods in Plasma, close other apps using the AirPods control channel and add **PlasmaPods** in **System Tray Settings** or **Add Widgets**.

Open **AirPods Settings → About and updates** to see the running version and update status. With the AirPods disconnected, open **About and updates** directly from the widget. For a per-user installation, **Check for updates** installs a newer verified release immediately, even when daily checks are off. A desktop notification links to the release notes after installation. Log out and back in to reload the widget.

To disable daily updates for a per-user install, run `systemctl --user disable --now plasmapods-update.timer`. If you installed a [system package](docs/packaging.md#system-installation), use your package manager for updates and removal.

## Uninstall

Disable proximity for each pair and wait for KWallet to confirm removal. Remove the widget from Plasma. For system packages, follow the [removal steps](docs/packaging.md#system-installation). For a user installation, run these commands from the source directory or extracted archive.

```sh
systemctl --user disable --now plasmapods.service &&
./scripts/uninstall &&
systemctl --user daemon-reload
```

This keeps your preferences and battery history.

---

[Contribute](CONTRIBUTING.md) · [Report a security issue privately](SECURITY.md) · [Protocol credits](NOTICE) · [License](LICENSE)

AirPods is a trademark of Apple Inc. PlasmaPods is independent of Apple and KDE.
