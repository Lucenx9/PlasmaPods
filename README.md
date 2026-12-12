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
- A partial battery report updates only the components it includes. An explicit unavailable reading clears that value. Disconnecting clears live readings. Optimized charging holds retain the reported percentage. Only AirPods Pro 3 expose the charge limit switch, after a valid report from the device.
- Listening modes change when the AirPods report them. A change via the stem also ends the wait. The adaptive slider shows how much noise to let through. Other settings marked “sent” are requests that the firmware may ignore. A dash means no reading is available. Click a switch with a dash to turn it on or off.
- Press and Hold adjusts the duration. Changing the microphone may interrupt a connection to another device. Personalized Volume and Conversation Awareness send settings to the AirPods. For conversations, choose a volume cap, a percentage of the starting volume or playback pause. Volume defaults to **Unchanged**. A second speech stage uses 60% of the chosen level. Resuming after a conversation requires a separate opt-in and a pause shorter than 30 seconds. A reported playback interruption cancels automatic resume. A player that omits its status change signals can hide manual actions. PlasmaPods fades back on conversation end or after 60 seconds without updates. It skips boosted or unbalanced outputs and stops adjusting if the output or volume changes. A lost output or abrupt service stop can prevent restoration.
- Volume and mute target the Bluetooth output matching the AirPods address. Auto Pause is off by default. Choose to pause on the first or last removal. Playback pause requires a single active stream and a single matching local MPRIS player on the AirPods output. PlasmaPods checks process IDs and can match the desktop entry to a portal app ID or executable name. Missing or ambiguous metadata can prevent pausing, particularly with Flatpak, Snap, Chromium and Electron. With Auto Pause enabled, **Resume when worn again** can restart a single player paused by PlasmaPods within 30 seconds. It requires the previous ear count, the same paused player and stream on the same output, and no active audio streams. Players that destroy paused streams cannot resume automatically.
- On AirPods 4 ANC, 5, Pro 2 and Pro 3 you can enable double and triple presses for next and previous track for the current connection. Enable only if native Bluetooth controls do not already skip tracks. PlasmaPods forwards presses to one unambiguous active MPRIS player.
- AirPods Settings displays firmware when reported. Rename accepts 1–255 UTF-8 bytes and waits for device metadata to confirm. Serial numbers are hidden until requested and cleared from the display when leaving settings. Other processes on your session bus can explicitly request them. They are excluded from normal snapshots and diagnostics.
- Right-click the panel icon for supported listening modes and Conversation Awareness. Enable the panel percentage in Preferences to replace the icon with the lowest available earbud charge or the Max battery level. The case is excluded. Without a reading, the icon returns.
- Language and panel percentage are global. Pause, resume, conversation volume and connection alerts are saved per Bluetooth address in `$XDG_CONFIG_HOME/plasmapods/preferences.json`, normally under `~/.config`. Existing settings become defaults. Keep this file private. PlasmaPods leaves radio power, audio profiles and codecs to Plasma, BlueZ and WirePlumber. Proximity and automatic connection are separate opt-ins per pair.

## AirPods Settings

- **AirPods controls** lists the actions for your model. Choose at least two listening modes for a long press, then press Apply. On Pro 2 and 3, Off needs a confirmed Allow Off Mode setting. Available controls include press timing, volume swipe and interval, tone volume, call gestures and the direction of the Digital Crown. Call gestures are headphone settings.
- **Audio and playback** can make the current pair the default output. This is a separate action from selecting a device. Your audio server decides what happens to existing streams. **Restore these settings on reconnect** saves a snapshot of the confirmed mode, adaptive level, personalized volume and conversation setting. On the next connection PlasmaPods waits one second after recognizing the model, then requests only supported changes for which a reading arrived. A manual command cancels the pending restore. Turn it off to clear the snapshot, then on again to replace it.
- **Panel and notifications** can warn at 20% and 10% per discharging earbud or headset. A warning resets when charge rises more than three points above its threshold or a new connection starts. The case is excluded. Wear reports distinguish primary and secondary earbuds, whose roles can change. The panel summarizes their status. Settings shows each role separately without guessing the sides.
- After installing, log out and back in. Open **System Settings → Keyboard → Shortcuts** and search for **PlasmaPods**. Assign keys for Noise Control Off, Noise Cancellation, Transparency or Adaptive. All four start unassigned. They use `busctl` to request a mode on the current pair through the running service. Device restrictions still apply. The widget can stay closed.
- Enable **Show listening mode changes on screen** to use Plasma’s on-screen display while the widget is loaded. Changes from the widget, a shortcut or a stem appear after the AirPods report the new mode. The first reading on connection is silent.
- **Share battery level with Plasma** is off by default. When enabled for a pair, PlasmaPods offers BlueZ the lowest available earbud percentage or the Max battery percentage on the system bus. This reading is available to other local clients. Display in Plasma’s battery monitor depends on BlueZ battery provider support and UPower. PlasmaPods leaves an existing battery provider alone and stops sharing if no reading is available or the connection closes. Individual percentages and case charge remain in PlasmaPods. The demo never registers a provider.

## Profiles, history and CLI

**Listening profiles** stores confirmed settings for Music, Work, Travel and Gaming per pair. A profile holds the listening mode and any confirmed adaptive level, personalized volume and conversation setting. Save one before adding a rule. The optional rule checks the active audio application about every three seconds. Click **Assign the playing app**, or enter the ID manually. The service uses the portal application ID first, then the audio application ID and finally the executable name. A single identifiable app on these AirPods can trigger a profile. Manual changes persist across pauses until another identifiable app plays or the pair reconnects. Removing a rule keeps the profile.

**Battery history** is off by default. It records at most 48 snapshots per pair, at least three minutes apart, under `$XDG_STATE_HOME/plasmapods/history` (normally `~/.local/state/plasmapods/history`). Filenames contain the device address. Turn history off to erase it or clear it to start again. Estimates use at least three readings from the current discharge over 15 minutes and a fall of at least three percentage points. Remaining time assumes the same usage continues.

With one selected pair, `plasmapods-cli history clear` erases its readings and `plasmapods-cli history off` also stops recording. Both work while offline. To disable recording for every pair and erase all files including previously unpaired devices, run `~/.local/bin/plasmapods-cli history erase-all`. The user service must be running. Other session bus clients can read enabled history and saved application rules.

**Device and diagnostics** shows reported firmware versions and live checks. The CLI uses the current pair on the same session bus. The diagnostics report omits names, serials, addresses, rules and history. These examples include device changes. Wait for the AirPods to confirm the mode before saving. The last line removes the rule.

```sh
~/.local/bin/plasmapods-cli diagnostics
~/.local/bin/plasmapods-cli mode adaptive
~/.local/bin/plasmapods-cli profile save music
~/.local/bin/plasmapods-cli profile apply music
~/.local/bin/plasmapods-cli rule music com.spotify.Client
~/.local/bin/plasmapods-cli rule music -
```

See the [isolated microphone experiment and optional KDE Connect commands](docs/microphone.md). There is no live microphone capture or automatic phone transfer.

## Proximity and connection

Enable proximity for each pair of earbuds while connected. The service requests the identity and encryption keys through AACP. Permit access to the local KWallet 6 wallet. A desktop notification confirms storage. No keys go into preferences, the widget API, debug logs or a plaintext fallback. Disable proximity before unpairing to remove that pair’s entry from the PlasmaPods folder. If KWallet denies deletion or the service stops before confirmation, remove the entry manually. Loaded keys remain in service memory while the device is enabled and paired.

When disconnected, PlasmaPods uses BlueZ Advertisement Monitor on the powered default adapter. It checks private addresses against the identity key and decrypts battery data in supported 27-byte Apple paired advertisements. Native Plasma notifications show available percentages and charging state. Repeated readings within 90 seconds of one another do not trigger another popup. These readings stay outside live AACP session state. The monitor registers again after logind reports resume. Missing BlueZ monitor support, missing keys or firmware that does not advertise this format can prevent detection.

Automatic connection is a separate per-device opt-in. It requires a valid reading, an idle advertisement and no active paired AirPods in the catalog. After a disconnect in KDE, a new detection requires at least 90 seconds without valid advertisements. Only the paired Classic Bluetooth device is a connection target. The service waits at least two minutes between attempts and remembers the last 64 attempted private addresses per device in memory. Disconnecting from PlasmaPods blocks automatic connection until a manual reconnect, disabling proximity or a daemon restart. Ordinary user connections still work. The BLE format has no message authentication tag or replay counter. A matching address and plausible readings are not proof of physical presence.

Proximity is experimental and off by default. Opening the lid may produce an advertisement but is not a guaranteed trigger. Max is excluded. The standard notice remains available on first detection. With the optional lid animation enabled, the loaded widget also displays a popup on a live closed-to-open transition within 90 seconds. Cached BlueZ data cannot trigger this animation or create a timestamped reading. A case already open can go unnoticed. The offline panel shows the last BLE reading and its time for up to 15 minutes. This cache stays in memory and clears when proximity is disabled. The demo can simulate lid transitions.

## Verification

Run `./scripts/check` for formatting, Clippy, Rust tests, private D-Bus tests with simulated BlueZ and MPRIS devices, startup without Bluetooth and Qt Quick tests in both languages.

To verify on AirPods Pro 2 hardware, follow the [hardware checklist](.scratch/plasma/issues/01-airpods-pro-2.md). Use anonymized examples for any new protocol fixtures.

## Uninstall

Disable proximity for each pair and wait for KWallet removal confirmation. Remove the widget and run `systemctl --user disable --now plasmapods.service`. Remove the following files and directory, then run `systemctl --user daemon-reload`.

- `~/.local/bin/plasmapods` and `~/.local/bin/plasmapods-cli`
- To erase stored preferences and history, also remove `${XDG_CONFIG_HOME:-$HOME/.config}/plasmapods` and `${XDG_STATE_HOME:-$HOME/.local/state}/plasmapods/history`.
- `${XDG_DATA_HOME:-$HOME/.local/share}/kglobalaccel/io.github.Lucenx9.PlasmaPods.desktop`
- `${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/plasmapods.service`
- `${XDG_DATA_HOME:-$HOME/.local/share}/plasma/plasmoids/io.github.Lucenx9.PlasmaPods`

## Architecture and license

The Rust service owns the session bus name and interface `io.github.Lucenx9.PlasmaPods` at `/PlasmaPods`. Pass the previous JSON snapshot to `Wait(s)`, or an empty string on first use. It returns on change or after 18 seconds. `Set(ss)` takes a key and a decimal string, except for `profileRule` (slot 1–4 followed by a colon and an optional application ID), `rename` (a name) and `select` or `forget` (an ID from `pairs` valid for the lifetime of the service). Pass `current` before the key and value to `SetFor(sss)` to reject a command after the active pair changes. `SerialNumbers()` returns a JSON array with device, left and right serials or null entries. For `language`, use `0` for System, `1` for English and `2` for Italian. The widget does not run shell commands.

See the [design decision](docs/adr/0001-plasma.md), [review notes](docs/review.md), [integration review](.scratch/integration/review.md) and [protocol credits](NOTICE). Licensed under [AGPL-3.0-only](LICENSE).
