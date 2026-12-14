# PlasmaPods user guide

[PlasmaPods](../README.md) · [Italiano](guide.it.md)

## Demo

Run the examples from the project directory after following the [demo instructions](../README.md#try-it-without-installing).

Use `PLASMAPODS_DARK=1 ./scripts/demo` for Breeze Dark. Run `./scripts/demo A3048 A2096` to switch between two simulated pairs from the name menu.

| Simulated profile | Try it | What to look for |
| --- | --- | --- |
| AirPods Pro 2 | `./scripts/demo A3048` | Three battery rings and Adaptive Audio |
| AirPods 4 | `./scripts/demo A3053` | Earbud and case readings, no noise controls |
| AirPods Max 1 | `./scripts/demo A2096` | One battery ring, Transparency and ANC |

<details>
<summary>Compare AirPods 4 and AirPods Max in the demo</summary>

<p align="center">
  <img width="335" src="images/airpods-4-en.png" alt="AirPods 4 with three battery rings, Auto Pause and volume">
  <img width="335" src="images/max-en.png" alt="AirPods Max with one battery ring and three listening modes">
</p>

</details>

Check the [full model list and verification steps](compatibility.md). To [report hardware results](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml), include the model number, firmware, Plasma and BlueZ versions and what worked. Run `./scripts/diagnostics` with the installed service running and review the local report before sharing. Omit Bluetooth names, addresses, serial numbers and keys. Report [security issues privately](../SECURITY.md).

## Installation

Follow the [installation steps](../README.md#install-or-update). The prebuilt archive installs the widget and starts the service now and at each graphical login. If you installed only the old `.plasmoid`, the full archive replaces that local copy. Avoid mixing a local copy with a system package.

## Updates

**Prebuilt archive** · A systemd user timer checks GitHub daily and catches up at login after a missed check. It uses Python 3 and `curl` without signing in. It downloads only newer versions listed on `main`, checks the approved SHA-256 digest and updates the widget and service together. Beta installations can receive newer betas. Once you reach a stable version you get only stable releases.

| Action | Command |
| --- | --- |
| Check and install now | `systemctl --user start plasmapods-update.service` |
| Next check | `systemctl --user list-timers plasmapods-update.timer` |
| Disable | `systemctl --user disable --now plasmapods-update.timer` |
| Resume | `systemctl --user enable --now plasmapods-update.timer` |
| Last result | `journalctl --user -u plasmapods-update.service -n 25` |

Manual updates preserve your timer choice. You can also install a newer verified archive with `./scripts/install --prebuilt`. Preferences and history stay in place. An active service restarts during the update. If the panel still shows the old widget, log out and back in. If verification fails, the archive is discarded. Check the log before retrying.

**System packages** · Follow the [packaging guide](packaging.md#system-installation) for Debian, Fedora and Arch. Only the per-user archive includes the timer. Use `plasmapods-cli` in place of `~/.local/bin/plasmapods-cli` in the examples below.

Inspect service logs with `journalctl --user -u plasmapods.service -b`.

## Language

Open AirPods Settings and select a language. **System** follows Plasma and falls back to English if a translation is unavailable. Changes apply immediately, even while disconnected if the service is running. The demo keeps the selection until you close it.

## Connected devices

PlasmaPods listens for BlueZ events on a persistent connection. It uses one paired device advertising the AACP UUID on the default adapter. When several pairs are available, choose one from the name menu. A dot marks connected pairs. Selecting an offline pair requests a Bluetooth connection. PlasmaPods does not disconnect the previous pair or change the default output itself. Communication errors trigger a retry after five seconds. Repeated connection alerts for the same pair are limited to one every 30 seconds.

AirPods Settings displays firmware when reported. Rename accepts 1–255 UTF-8 bytes and waits for device metadata to confirm. Serial numbers are hidden until requested and cleared from the display when leaving settings. Other processes on your session bus can explicitly request them. They are excluded from normal snapshots and diagnostics.

## Panel and shortcuts

Right-click the panel icon for supported listening modes and Conversation Awareness. Enable the panel percentage in Preferences to replace the icon with the lowest available earbud charge or the Max battery level. The case is excluded. Without a reading, the icon returns.

After installing, log out and back in. Open **System Settings → Keyboard → Shortcuts** and search for **PlasmaPods**. Assign keys for Noise Control Off, Noise Cancellation, Transparency or Adaptive. All four start unassigned. They use `busctl` to request a mode on the current pair through the running service. Device restrictions still apply. The widget can stay closed.

Enable **Show listening mode changes on screen** to use Plasma’s on-screen display while the widget is loaded. Changes from the widget, a shortcut or a stem appear after the AirPods report the new mode. The first reading on connection is silent.

## Listening modes

Listening modes change when the AirPods report them. A change via the stem also ends the wait. The adaptive slider shows how much noise to let through. Other settings marked “sent” are requests that the firmware may ignore. When a supported control has no reading, **saved** marks your choice for this pair and **default** marks a starting value. A report from the AirPods replaces the hint. Missing measurements still show a dash.

PlasmaPods remembers your switches, sliders, gestures and confirmed listening mode per pair. It requests supported changes again on reconnect. A value shown by default never triggers a write. The initial cycle is Noise Cancellation and Transparency, with one press to mute and two to end a call. Press timing and swipe interval start at Standard. The widget assumes volume swipe on, regular Crown direction, and one-ear cancellation, Allow Off Mode, Personalized Volume and Conversation Awareness off. The adaptive slider starts in the middle and tone volume at 75%. **Widget default** marks a display assumption. The 75% tone level and standard swipe interval follow [LibrePods 89356c0](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/presentation/screens/AccessibilitySettingsScreen.kt). The midpoint and switch positions are PlasmaPods choices. Apple documents the [cycle](https://support.apple.com/en-us/108764) and [call gestures](https://support.apple.com/guide/airpods/dev57e5b7e58/27/web/27). Select a switch marked **widget default** to explicitly enable or disable it.

If a setting still shows “sent” after a short pause, PlasmaPods requests fresh reports from the AirPods without repeating the change. Noise Cancellation with one AirPod and Off mode still require confirmation. Some firmware may only report a setting on reconnect.

![Waiting for confirmation in the demo](images/listening-confirmation-en.png)

![AirPods controls before any reports in the demo](images/default-controls-en.png)

**AirPods controls** lists the actions for your model. Choose at least two listening modes for a long press, then press Apply. On Pro 2 and 3, Off needs a confirmed Allow Off Mode setting. Available controls include press timing, volume swipe and interval, tone volume, call gestures and the direction of the Digital Crown. Call gestures are headphone settings.

If you saved a cycle that includes Off, PlasmaPods waits for the AirPods to confirm permission before restoring it. Changing Allow Off Mode yourself cancels that pending restore. [See the controls with a larger tone volume label](images/controls-large-en.png).

## Listening profiles

**Listening profiles** stores confirmed settings for Music, Work, Travel and Gaming per pair. A profile holds the listening mode and any confirmed adaptive level, personalized volume and conversation setting. Save one before adding a rule. The optional rule checks the active audio application about every three seconds. Click **Assign the playing app**, or enter the ID manually. The service uses the portal application ID first, then the audio application ID and finally the executable name. If all three and the process ID are missing, the icon, app name and node name must identify a single local MPRIS player playing one stream on these AirPods. A single identifiable app on these AirPods can trigger a profile. Manual changes persist across pauses until another identifiable app plays or the pair reconnects. Removing a rule keeps the profile.

**Audio and playback** can make the current pair the default output. This is a separate action from selecting a device. Your audio server decides what happens to existing streams. **Restore these settings on reconnect** saves a snapshot of the confirmed mode, adaptive level, personalized volume and conversation setting. On the next connection PlasmaPods waits one second after recognizing the model, then requests only supported changes for which a reading arrived. A manual command cancels the pending restore. This snapshot takes precedence over the individual settings it captures. Changes to those settings are temporary while it is on. Turn it off to clear the snapshot. Your earlier individual choices are available again on reconnect.

## Playback and conversations

Volume and mute target the Bluetooth output matching the AirPods address.

On a fresh setup, **Auto Pause** and **Resume when worn again** are on. PlasmaPods pauses when you remove the first AirPod. Playback can resume within 30 seconds once you’re wearing the same number of AirPods as before. You can turn off either feature or choose **Pause only when the last AirPod is removed**. Turning off Auto Pause suspends automatic resume. Turning it back on restores your previous resume choice for this pair.

To pause playback, PlasmaPods needs one active stream on the AirPods and exactly one matching local MPRIS player. It checks the portal app ID first. For native streams it checks the process ID or executable name.

If both process details are missing, PlasmaPods compares the audio stream’s `application.id` with the player’s MPRIS `DesktopEntry`. If the stream also lacks that ID, the icon name must match the desktop entry, and the application and node names must agree with the last part of the entry. A display name alone is insufficient. Missing or ambiguous metadata can prevent pausing, particularly with Flatpak, Snap, Chromium and Electron.

PlasmaPods can resume only a player it paused, with the same stream on the same output and no other active audio streams. When you put an AirPod back in, PlasmaPods can resume a video if Chromium confirms the pause over MPRIS, even while the browser keeps its stream running silently for a few seconds. Players that destroy paused streams cannot resume automatically.

On AirPods 4 ANC, 5, Pro 2 and Pro 3 you can enable double and triple presses for next and previous track. The widget remembers this opt-in per pair. Enable only if native Bluetooth controls do not already skip tracks. PlasmaPods forwards presses to one unambiguous active MPRIS player.

Press and Hold adjusts the duration. Changing the microphone may interrupt a connection to another device. Personalized Volume and Conversation Awareness send settings to the AirPods. For conversations, choose a volume cap, a percentage of the starting volume or playback pause. Volume defaults to **Unchanged**. A second speech stage uses 60% of the chosen level. Resuming after a conversation requires a separate opt-in and a pause shorter than 30 seconds. A reported playback interruption cancels automatic resume. A player that omits its status change signals can hide manual actions. PlasmaPods fades back on conversation end or after 60 seconds without updates. It skips boosted or unbalanced outputs and stops adjusting if the output or volume changes. A lost output or abrupt service stop can prevent restoration.

## Battery

A partial battery report updates only the components it includes. An explicit unavailable reading clears that value. Disconnecting clears live readings. Optimized charging holds retain the reported percentage. Only AirPods Pro 3 expose the charge limit switch, after a valid report from the device.

**Panel and notifications** can warn at 20% and 10% per discharging earbud or headset. A warning resets when charge rises more than three points above its threshold or a new connection starts. The case is excluded. Wear reports distinguish primary and secondary earbuds, whose roles can change. The panel summarizes their status. Settings shows each role separately without guessing the sides.

**Share battery level with Plasma** is off by default. When enabled for a pair, PlasmaPods offers BlueZ the lowest available earbud percentage or the Max battery percentage on the system bus. This reading is available to other local clients. Display in Plasma’s battery monitor depends on BlueZ battery provider support and UPower. PlasmaPods leaves an existing battery provider alone and stops sharing if no reading is available or the connection closes. Individual percentages and case charge remain in PlasmaPods. The demo never registers a provider.

**Battery history** is off by default. It records at most 48 snapshots per pair, at least three minutes apart, under `$XDG_STATE_HOME/plasmapods/history` (normally `~/.local/state/plasmapods/history`). Filenames contain the device address. Turn history off to erase it or clear it to start again. Estimates use at least three readings from the current discharge over 15 minutes and a fall of at least three percentage points. Remaining time assumes the same usage continues.

With one selected pair, `plasmapods-cli history clear` erases its readings and `plasmapods-cli history off` also stops recording. Both work while offline. To disable recording for every pair and erase all files including previously unpaired devices, run `~/.local/bin/plasmapods-cli history erase-all`. The user service must be running. Other session bus clients can read enabled history and saved application rules.

## Proximity and connection

Proximity is experimental and off by default. Opening the lid may produce an advertisement but is not a guaranteed trigger. Max is excluded. The standard notice remains available on first detection. With the optional lid animation enabled, the loaded widget also displays a popup on a live closed-to-open transition less than 90 seconds after the last live closed reading. Cached BlueZ data cannot trigger this animation or create a timestamped reading. A case already open can go unnoticed. The offline panel shows the last BLE reading and its time for up to 15 minutes. This cache stays in memory and clears when proximity is disabled. The demo can simulate lid transitions.

Enable proximity for each pair of earbuds while connected. The service requests the identity and encryption keys through AACP. Permit access to the local KWallet 6 wallet. A desktop notification confirms storage. No keys go into preferences, the widget API, debug logs or a plaintext fallback. Disable proximity before unpairing to remove that pair’s entry from the PlasmaPods folder. If KWallet denies deletion or the service stops before confirmation, remove the entry manually. Loaded keys remain in service memory while the device is enabled and paired.

When disconnected, PlasmaPods uses BlueZ Advertisement Monitor on the powered default adapter. It checks private addresses against the identity key and decrypts battery data in supported 27-byte paired records, including records with length flags or other records in the same Apple advertisement. Native Plasma notifications show available percentages and charging state. Repeated readings within 90 seconds of one another do not trigger another popup. These readings stay outside live AACP session state. The monitor registers again after logind reports resume. Missing BlueZ monitor support, missing keys or firmware that does not advertise this format can prevent detection.

Automatic connection is a separate per-device opt-in. It requires a valid reading, an idle advertisement and no active paired AirPods in the catalog. After a disconnect in KDE, a new detection requires at least 90 seconds without valid advertisements. Only the paired Classic Bluetooth device is a connection target. The service waits at least two minutes between attempts and remembers the last 64 attempted private addresses per device in memory. Disconnecting from PlasmaPods blocks automatic connection until a manual reconnect, disabling proximity or a daemon restart. Ordinary user connections still work. The BLE format has no message authentication tag or replay counter. A matching address and plausible readings are not proof of physical presence.

## Stored data

Language and panel percentage are global. Pause, resume, conversation volume and connection alerts are saved per Bluetooth address in `$XDG_CONFIG_HOME/plasmapods/preferences.json`, normally under `~/.config`. Existing settings become defaults. Keep this file private. PlasmaPods leaves radio power, audio profiles and codecs to Plasma, BlueZ and WirePlumber. Proximity and automatic connection are separate opt-ins per pair.

The [uninstaller](../README.md#uninstall) keeps your data. To erase it, remove `${XDG_CONFIG_HOME:-$HOME/.config}/plasmapods` and `${XDG_STATE_HOME:-$HOME/.local/state}/plasmapods/history`.

## CLI

**Device and diagnostics** shows reported firmware versions and live checks. The CLI uses the current pair on the same session bus. The diagnostics report omits names, serials, addresses, rules and history. Run diagnostics with the service running.

```sh
~/.local/bin/plasmapods-cli diagnostics
```

The following example changes the listening mode.

```sh
~/.local/bin/plasmapods-cli mode adaptive
```

Wait for the AirPods to confirm the mode. These commands overwrite the Music profile, apply it, and assign it to Spotify.

```sh
~/.local/bin/plasmapods-cli profile save music
~/.local/bin/plasmapods-cli profile apply music
~/.local/bin/plasmapods-cli rule music com.spotify.Client
```

This command removes the rule and keeps the profile.

```sh
~/.local/bin/plasmapods-cli rule music -
```

Choose **Automatic**, **Right** or **Left** under **Audio and playback → Microphone**. PlasmaPods remembers your choice for this pair and sends it on reconnect. Without a saved choice or a reading from the AirPods, the widget shows **Automatic** as the default. The side is independent of HD.

![Default microphone side in the simulated widget](images/mic-side-en.png)

With a recognized pair and stereo A2DP output, you can enable **HD microphone (Experimental)** in the same menu. If your app opens the Bluetooth microphone first, choose **Enable HD and keep stereo**. This may pause automatic hands-free switching for all Bluetooth headsets until HD stops. Choose **Enable HD without changes** to leave WirePlumber alone. Select **PlasmaPods HD** in your app. HD stays available between calls. Check the indicator after hanging up because an app can keep the microphone open. To reuse the same mode on future connections of this pair, turn on **Remember this choice when these AirPods reconnect** before enabling HD. The switch starts on when a choice is already saved. Press the microphone in the widget to turn off HD and forget the choice. This experimental mode is off by default. See the [experiment and optional KDE Connect commands](microphone.md).

## Verification

Development uses Debian 13, Plasma 6.3, Qt 6.8 and Rust 1.94.0. Tests require Python 3.11 or later.

Run `./scripts/check` to verify version consistency, agent workflows with local fixtures, translations, formatting, Clippy and Rust tests. The checks also cover simulated BlueZ and MPRIS devices on private buses, demo resource use, startup without Bluetooth and Qt Quick in the supported languages.

To verify on AirPods Pro 2 hardware, follow the [hardware checklist](https://github.com/Lucenx9/PlasmaPods/blob/main/.scratch/plasma/issues/01-airpods-pro-2.md). Use anonymized examples for any new protocol fixtures.

## Architecture and license

The Rust service owns the session bus name and interface `io.github.Lucenx9.PlasmaPods` at `/PlasmaPods`. Pass the previous JSON snapshot to `Wait(s)`, or an empty string on first use. It returns on change or after 18 seconds. `Set(ss)` takes a key and a decimal string, except for `profileRule` (slot 1–4 followed by a colon and an optional application ID), `rename` (a name) and `select` or `forget` (an ID from `pairs` valid for the lifetime of the service). Pass `current` before the key and value to `SetFor(sss)` to reject a command after the active pair changes. `SerialNumbers()` returns a JSON array with device, left and right serials or null entries. For `language`, use `0` for System, `1` for English and `2` for Italian. The widget prefixes hardware choices with `remember.` (for example `remember.stem`) to persist them. Unprefixed hardware commands keep their previous behavior. The widget does not run shell commands.

See the [design decision](adr/0001-plasma.md), [review notes](review.md), [integration review](https://github.com/Lucenx9/PlasmaPods/blob/main/.scratch/integration/review.md) and [protocol credits](../NOTICE). Licensed under [AGPL-3.0-only](../LICENSE).

[PlasmaPods logo](branding/logo.svg) · [Social preview](branding/social-preview.png)
