# PlasmaPods

English · [Italiano](README.it.md)

Check AirPods battery levels, change listening modes and adjust the volume from the KDE Plasma 6 panel. PlasmaPods uses a Rust service and a native QML widget.

**Experimental.** The widget, D-Bus service and simulated devices have passed automated tests. Bluetooth compatibility still needs hardware verification. AirPods Pro 2 are the reference model.

![PlasmaPods controls in demo mode](docs/images/panel.png)
![AirPods settings in demo mode](docs/images/settings.png)

## Try it without installing

From a graphical KDE session, run `./scripts/demo`. For Breeze Dark, run `PLASMAPODS_DARK=1 ./scripts/demo`. The demo starts the real widget and Rust service with simulated data on a private session bus. Closing the window stops the demo. It does not open Bluetooth, change system volume or save preferences.

The default demo uses AirPods Pro 2. Run `./scripts/demo A3048 A2096` to switch between two simulated pairs. Try `./scripts/demo A3053` for AirPods 4 or `./scripts/demo A2096` for AirPods Max. See [model profiles and verification](docs/compatibility.md). All profiles have simulated coverage. Run `./scripts/diagnostics` to print a local report without the Bluetooth name, address or serial numbers.

## Language

Choose **System**, **English** or **Italiano** in AirPods Settings. System follows Plasma’s language and falls back to English for unsupported languages. You can also change the language while disconnected if the service is running. Changes take effect immediately. In the demo the selection lasts until you close the window.

## Requirements

Development uses Debian 13, Plasma 6.3, Qt 6.8 and Rust 1.94. Building requires Cargo, a C linker, pkg-config and libdbus headers. The widget needs Plasma 6.3 or later with Kirigami, Qt Quick Controls and the Plasma workspace D-Bus QML module. The service uses BlueZ, the session bus and the systemd user manager. Volume control requires PipeWire Pulse and a version of `pactl` with JSON support. Connection alerts use `notify-send`.

On Debian with KDE and Rust already installed, add the development and test dependencies with

```sh
sudo apt install build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

## Install or update

Run `./scripts/package` to build an archive locally. The GitHub Actions workflow builds it after checks on Debian 13 x86-64. Extract the archive from a trusted build and substitute `./scripts/install --prebuilt` for `./scripts/install` to install without Rust. The archive includes the source. The desktop and audio requirements above still apply.

Pair your AirPods in Plasma’s Bluetooth settings. Close LibrePods and any other program using the AirPods control channel. The installer writes to your user profile.

```sh
./scripts/install
systemctl --user daemon-reload
systemctl --user reenable plasmapods.service
systemctl --user restart plasmapods.service
```

Add **PlasmaPods** from System Tray Settings or Add Widgets. Choose one location. The paired earbuds icon uses 22 logical pixels when space permits. Run the same commands to update. The `reenable` step moves older installations to `graphical-session.target` so the service starts at each graphical login. You may need to log out and back in to reload QML changes.

Inspect service logs with `journalctl --user -u plasmapods.service -b`.

## Behavior and limitations

- PlasmaPods listens for BlueZ events on a persistent connection. It uses one paired device advertising the AACP UUID on the default adapter. When several pairs are available, choose one from the name menu. A dot marks connected pairs. Selecting an offline pair requests a Bluetooth connection. PlasmaPods does not disconnect the previous pair or change the default output itself. Communication errors trigger a retry after five seconds. Repeated connection alerts for the same pair are limited to one every 30 seconds.
- A partial battery report updates only the components it includes. An explicit unavailable reading clears that value. Disconnecting clears all readings.
- Listening modes change when the AirPods report them. A change via the stem also ends the wait. The adaptive slider shows how much noise to let through. Other settings marked “sent” are requests that the firmware may ignore. A dash means no reading is available. Click a switch with a dash to turn it on or off.
- Press and Hold adjusts the duration. Changing the microphone may interrupt a connection to another device. Personalized Volume and Conversation Awareness send settings to the AirPods. To lower computer volume too, set **Volume during conversations** to a cap. It defaults to **Unchanged**. The second speech stage uses 60% of the cap. PlasmaPods fades back on conversation end or after 60 seconds without updates. It skips boosted or unbalanced outputs and stops adjusting if the output or volume changes. A lost output or abrupt service stop can prevent restoration.
- Volume and mute target the Bluetooth output matching the AirPods address. Auto Pause is off by default. When enabled, removing an earbud pauses playing MPRIS players whose active streams use only that output. PlasmaPods checks process IDs and can match the desktop entry to a portal app ID or executable name. Missing or ambiguous metadata can prevent pausing, particularly with Flatpak, Snap, Chromium and Electron. With Auto Pause enabled, **Resume when worn again** can restart a single player paused by PlasmaPods within 30 seconds. It requires the previous ear count, the same paused player and stream on the same output, and no active audio streams. Players that destroy paused streams cannot resume automatically.
- On AirPods 4 ANC, 5, Pro 2 and Pro 3 you can enable double and triple presses for next and previous track for the current connection. Enable only if native Bluetooth controls do not already skip tracks. PlasmaPods forwards presses to one unambiguous active MPRIS player.
- AirPods Settings displays firmware when reported. Rename accepts 1–255 UTF-8 bytes and waits for device metadata to confirm. Serial numbers are hidden until requested and cleared from the display when leaving settings. Other processes on your session bus can explicitly request them. They are excluded from normal snapshots and diagnostics.
- Right-click the panel icon for supported listening modes and Conversation Awareness. Enable the panel percentage in Preferences to replace the icon with the lowest available earbud charge or the Max battery level. The case is excluded. Without a reading, the icon returns.
- Language and panel percentage are global. Pause, resume, conversation volume and connection alerts are saved per Bluetooth address in `$XDG_CONFIG_HOME/plasmapods/preferences.json`, normally under `~/.config`. Existing settings become defaults. Keep this file private. PlasmaPods leaves radio power, audio profiles and codecs to Plasma, BlueZ and WirePlumber. It does not collect proximity keys, switch devices automatically or track the case over BLE.

## Verification

Run `./scripts/check` for formatting, Clippy, Rust tests, private D-Bus tests with simulated BlueZ and MPRIS devices, startup without Bluetooth and Qt Quick tests in both languages.

To verify on AirPods Pro 2 hardware, follow the [hardware checklist](.scratch/plasma/issues/01-airpods-pro-2.md). Use anonymized examples for any new protocol fixtures.

## Uninstall

Remove the widget and run `systemctl --user disable --now plasmapods.service`. Remove the following files and directory, then run `systemctl --user daemon-reload`.

- `~/.local/bin/plasmapods`
- `${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/plasmapods.service`
- `${XDG_DATA_HOME:-$HOME/.local/share}/plasma/plasmoids/io.github.Lucenx9.PlasmaPods`

## Architecture and license

The Rust service owns the session bus name and interface `io.github.Lucenx9.PlasmaPods` at `/PlasmaPods`. Pass the previous JSON snapshot to `Wait(s)`, or an empty string on first use. It returns on change or after 18 seconds. `Set(ss)` takes a key and a decimal string, except for `rename` (a name) and `select` (an ID from `pairs` valid for the lifetime of the service). Pass `current` before the key and value to `SetFor(sss)` to reject a command after the active pair changes. `SerialNumbers()` returns a JSON array with device, left and right serials or null entries. For `language`, use `0` for System, `1` for English and `2` for Italian. The widget does not run shell commands.

See the [design decision](docs/adr/0001-plasma.md), [review notes](docs/review.md) and [protocol credits](NOTICE). Licensed under [AGPL-3.0-only](LICENSE).
