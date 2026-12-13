# High-quality microphone over PipeWire

The standard service leaves this experiment off. The demo simulates the control without using a microphone. No AirPods model or firmware has passed a live capture test in PlasmaPods yet.

## Try it

1. For a simulation run `./scripts/demo A3048 A3053 A2096`. For an **experimental live session** you need a recognized pair, a stereo A2DP output, PipeWire with `pw-cat`, PipeWire Pulse with `pactl`, FFmpeg with AAC-ELD decoding, and systemd-logind. Set `PLASMAPODS_EXPERIMENTAL_MIC=1` for the daemon process. For a one-off test, stop the installed user service if running and start `PLASMAPODS_EXPERIMENTAL_MIC=1 ./target/debug/plasmapods` from a local build.
2. Open **Settings → Audio and playback → Microphone**. Choose Automatic, Right or Left where supported. In the same menu, check **High quality (PipeWire)** to make the virtual input available. This allows local apps with input access to use it. The side setting is independent. Max models have no side selector.
3. Choose **PlasmaPods HD** in the application. When a client starts the source, PlasmaPods requests microphone audio. Watch for the microphone icon in the panel. The widget reports active capture after the decoder produces samples. A level meter or audio processor can count as a client.
4. Use the microphone button in the widget header or uncheck High quality to stop. After streaming, closing the last client disarms the source. Pair changes, loss of A2DP, suspend and disconnect also disarm it. To exit the experiment, stop the test process and restart the user service if previously running.

The service never selects a default input or resets the output. WirePlumber can still choose the source automatically, especially if it is the only input or was previously selected. The stop button is available as soon as the source is armed. If audio is missing or playback changes, turn off the microphone. Keep the system's normal audio configuration. Report the model and firmware without addresses, serials, recordings or packet dumps.

## Compatibility and transport

All recognized AirPods, Pro and Max profiles can try the same stream when the experiment is enabled and a stereo A2DP sink is identified. This is eligibility to try, not a claim of device support. Unknown models cannot start capture. The trial fails closed if the source cannot be monitored, the decoder fails, or no PCM arrives in time. No audio is written to disk by the live path or included in D-Bus messages. A blocked consumer has a bounded queue and may lose frames. A normal shutdown (SIGINT or SIGTERM) requests a stop. If valid audio unexpectedly continues on a new eligible experimental connection, the daemon discards it and sends one stop request. Delivery during suspend or a lost radio link cannot be guaranteed.

[LibrePods #655](https://github.com/librepods-org/librepods/pull/655) describes the AACP 0x58 controls and AAC-ELD framing. The timing and format are provisional. The virtual input uses [pw-cat](https://docs.pipewire.org/page_man_pw-cat_1.html) in raw mode and observes its English verbose stream transitions. This text can vary by version. The isolated test uses PipeWire 1.4.2 and FFmpeg 7.1.6. For comparison see [Pods](https://github.com/superultrainc/pods#microphone).

## Reproducible experiment

Run `./scripts/mic-lab` with FFmpeg, PipeWire tools and jq installed. The Rust example parses synthetic packets containing two access units each. A temporary FLV stream carries the AAC configuration and 400 silent frames. At the proposed 64 kHz clock, 480 mono samples represent 7.5 ms. FFmpeg must produce 192,000 samples.

The lab creates an isolated PipeWire server with simultaneous mono and stereo streams. It also exercises the service's streaming decoder with synthetic packets, checks that no start is requested before a consumer connects, reads PCM and disconnects the consumer. A mock logind on a private D-Bus tests suspend cleanup. The lab uses no Bluetooth hardware. For each physical model, separately check intelligible speech, jitter, latency, continued stereo in both ears, client closure, suspend and reconnect with consent before declaring support.

## KDE Connect

KDE Connect's Run Commands plugin can invoke a fixed local command from a paired phone. The package test invokes the two fixed shell commands in a temporary home and verifies release and reconnection on a private D-Bus demo. This simulates the computer end of the interaction. The KDE Connect plugin and phone are outside that test. An optional command `"$HOME/.local/bin/plasmapods-cli" disconnect` releases the current pair from the computer. A separate `"$HOME/.local/bin/plasmapods-cli" connect` requests reconnection when just one offline pair is selected. Configure only on a trusted device. Each command targets the pair selected at invocation. With multiple offline pairs, choose one in Plasma.

Phone-side connection still needs a user action. No remote commands are installed, no keys are exchanged with the phone, and there is no automatic handoff or multipoint support. The phone integration has not been exercised on a physical device.
