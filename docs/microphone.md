# High-quality microphone over PipeWire

The standard service offers the HD microphone in the widget. It starts off unless you explicitly remember a choice for the selected pair. The demo simulates the control without using a microphone. One manual session on AirPods Pro 2 (A3047) confirmed HD capture in Discord with AAC playback after temporarily pausing automatic headset switching. Other models, firmware versions and long calls remain unverified.

## Try it

1. For a simulation run `./scripts/demo A3048 A3053 A2096`. For an **experimental live session** you need a recognized pair, a stereo A2DP output, PipeWire with `pw-cat`, GNU coreutils with `stdbuf`, PipeWire Pulse with `pactl`, FFmpeg with AAC-ELD decoding, and systemd-logind.
2. Open **Settings → Audio and playback → Microphone**. Choose Automatic, Right or Left where supported. In the same menu, select **HD microphone (Experimental)**. Choose **Enable HD and keep stereo** for apps that first open the Bluetooth microphone, or **Enable HD without changes** to leave routing policy alone. This allows local apps with input access to use it. The side setting is independent. Max models have no side selector.
3. To enable the same mode automatically when this pair reconnects, turn on **Remember this choice when these AirPods reconnect** before enabling HD. The switch starts off unless this pair already has a saved choice, so enabling HD again keeps it.
4. Choose **PlasmaPods HD** in the application. When a client starts the source, PlasmaPods requests microphone audio. Watch for the microphone icon in the panel. The widget reports active capture after the decoder produces samples. Until then the source sends silence, so an app that closes early leaves the input available. A level meter or audio processor can count as a client.
5. When PipeWire reports that the source has paused, PlasmaPods requests a stop and keeps the input available for the next call. Apps that keep the input open may continue capturing. Check the indicator after hanging up.
6. Press the microphone button in the widget header or uncheck **HD microphone (Experimental)** to remove the source and forget the choice. If HD is unavailable, choose **Forget automatic HD for these AirPods**. If the settings cannot be saved, HD stays off until PlasmaPods restarts, and the next successful settings change saves the opt-out. Pair changes, loss of A2DP, suspend and disconnect remove the source without erasing a saved choice. The service tries a saved choice when stereo becomes available on a connection, and again if stereo returns after a loss.

The service never selects a default input or resets the output. WirePlumber can still choose the source automatically, especially if it is the only input or was previously selected. The stop button is available as soon as the source is armed. If audio is missing or playback changes, turn off the microphone. Keep the system's normal audio configuration. Report the model and firmware without addresses, serials, recordings or packet dumps.

## Microphone side

[Apple documents Automatic as the default](https://support.apple.com/108764). The widget shows this fallback without writing to the AirPods. Choosing a side explicitly, including Automatic, saves it for the selected pair after the command is sent. PlasmaPods requests it again when it recognizes the pair on a new control connection, unless the device already reported the same value. The side command follows [LibrePods control 0x01](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/control_commands.md#L69-L71).

The microphone label shows **default** for the fallback, **saved** for a stored choice without a reading, and **sent** while waiting for confirmation. A report from the AirPods replaces the displayed value and clears the label suffix. The menu keeps the **saved** marker next to the choice for the next connection even if the AirPods report a different side. Turning HD off keeps the side preference.

## Keeping stereo in calls

![HD microphone options in a simulated widget](images/hd-stereo-en.png)

An app can open the Bluetooth input before switching to PlasmaPods HD. WirePlumber can then switch to hands-free mode and remove stereo playback. If HD is unavailable, release the Bluetooth input in the app, wait for stereo to return, then enable HD again. The restore delay defaults to four seconds on [WirePlumber 0.5.19](https://pipewire.pages.freedesktop.org/wireplumber/resources/releases.html).

**Enable HD and keep stereo** applies between calls until HD is turned off. Remembering this choice also authorizes the temporary change on future connections of this pair. If the selected pair exposes a WirePlumber headset loopback, PlasmaPods temporarily turns off `bluetooth.autoswitch-to-headset-profile` for **all Bluetooth headsets** in the session. This can change the default input. Check the app’s input before speaking. The option requires `wpctl`, `flock`, `timeout` and a user runtime directory. If protection is unavailable, the widget reports that the system manages switching and offers the regular HD source. The regular HD option and the demo never change this setting.

The helper uses runtime settings only. It leaves an existing opt-out alone and checks the current and saved values before restoring on stop, disconnect, suspend or daemon exit. A pipe also closes if the daemon crashes. Restoration is best effort if the helper itself is forcibly killed or WirePlumber becomes unreachable. If needed, check `wpctl settings bluetooth.autoswitch-to-headset-profile` and restore your previous value. The helper cannot distinguish a second identical runtime write from its own.

On builds containing [WirePlumber commit 5ee3fdc](https://github.com/PipeWire/wireplumber/commit/5ee3fdc93681329de62aa7e73788dc34841e2804), a [per-device rule](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/bluetooth.html) can already disable autoswitch for the pair. If no loopback is present, PlasmaPods leaves other headsets alone. The stock [0.5.19 code](https://github.com/PipeWire/wireplumber/blob/0.5.19/src/scripts/monitors/bluez/create-loopback-node.lua#L116) only checks the global setting. PlasmaPods does not install persistent rules or restart WirePlumber.

The stereo output can appear first after a case reconnect. The helper checks for the selected pair’s input every 250 ms for up to five seconds. If it never appears, HD remains available with the system policy unchanged. The helper checks the explicit Bluetooth address first. When absent, it accepts an exact address in the loopback source name used by [WirePlumber 0.5.11](https://github.com/PipeWire/wireplumber/blob/0.5.11/src/scripts/monitors/bluez.lua#L437-L502) and [0.5.13](https://github.com/PipeWire/wireplumber/blob/0.5.13/src/scripts/monitors/bluez.lua#L462-L561). See [compatibility evidence](compatibility.md#hd-microphone-evidence).

Run `python3 tests/autoswitch.py` with WirePlumber 0.5.19 and PipeWire to check policy restoration on a private session bus and a policy-only manager without hardware. The test uses no audio streams.

## Compatibility and transport

All recognized AirPods, Pro and Max profiles can try the same stream when a stereo A2DP sink is identified. This is eligibility to try, not a claim of device support. Unknown models cannot start capture. The trial fails closed if the source cannot be monitored, the decoder fails, or no PCM arrives in time. No audio is written to disk by the live path or included in D-Bus messages. A blocked consumer has a bounded queue and may lose frames. A normal shutdown (SIGINT or SIGTERM) requests a stop. If valid audio unexpectedly continues on a new eligible connection, the daemon discards it and sends one stop request. Delivery during suspend or a lost radio link cannot be guaranteed.

[LibrePods #655](https://github.com/librepods-org/librepods/pull/655) describes the AACP 0x58 controls and AAC-ELD framing. The timing and format are provisional. The virtual input uses [pw-cat](https://docs.pipewire.org/page_man_pw-cat_1.html) in raw mode and observes its English verbose stream transitions. This text can vary by version. For reusable inputs, [pw-cat 1.6.12](https://github.com/PipeWire/pipewire/blob/1.6.12/src/tools/pw-cat.c#L1662-L1665) reads raw PCM from stdin. PlasmaPods uses [stdbuf](https://www.gnu.org/software/coreutils/manual/html_node/stdbuf-invocation.html) to disable read-ahead and discards queued pipe data through `/proc/self/fd` on pause. Older widget requests retain single-call behavior. The isolated test uses PipeWire 1.4.2 and FFmpeg 7.1.6. For comparison see [Pods](https://github.com/superultrainc/pods#microphone).

## Reproducible experiment

Run `./scripts/mic-lab` with FFmpeg, PipeWire tools and jq installed. The Rust example parses synthetic packets containing two access units each. A temporary FLV stream carries the AAC configuration and 400 silent frames. At the proposed 64 kHz clock, 480 mono samples represent 7.5 ms. FFmpeg must produce 192,000 samples.

The lab creates an isolated PipeWire server with simultaneous mono and stereo streams. It also exercises the service's streaming decoder with synthetic packets, checks that no start is requested before a consumer connects, reads PCM and disconnects the consumer. A reusable source must return to ready after an app leaves before any audio and after each of two calls. A mock logind on a private D-Bus tests suspend cleanup. The lab uses no Bluetooth hardware. For each physical model, separately check intelligible speech, jitter, latency, continued stereo in both ears, client closure, suspend and reconnect with consent before declaring support.

## KDE Connect

KDE Connect's Run Commands plugin can invoke a fixed local command from a paired phone. The package test invokes the two fixed shell commands in a temporary home and verifies release and reconnection on a private D-Bus demo. This simulates the computer end of the interaction. The KDE Connect plugin and phone are outside that test. An optional command `"$HOME/.local/bin/plasmapods-cli" disconnect` releases the current pair from the computer. A separate `"$HOME/.local/bin/plasmapods-cli" connect` requests reconnection when just one offline pair is selected. Configure only on a trusted device. Each command targets the pair selected at invocation. With multiple offline pairs, choose one in Plasma.

Phone-side connection still needs a user action. No remote commands are installed, no keys are exchanged with the phone, and there is no automatic handoff or multipoint support. The phone integration has not been exercised on a physical device.
