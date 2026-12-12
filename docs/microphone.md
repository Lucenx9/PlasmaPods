# High-quality microphone feasibility

[LibrePods proposal 655](https://github.com/librepods-org/librepods/pull/655) describes an additional AAC-ELD microphone stream during stereo playback. The packet format, decoder configuration and clock in this experiment are hypotheses for AirPods Pro 2. See [NOTICE](../NOTICE) for the source revision.

## Reproducible experiment

Run `./scripts/mic-lab` with FFmpeg, PipeWire tools and jq installed. The Rust example parses synthetic type 0x58 packets with two access units each. A temporary FLV stream carries the AAC configuration and 400 silent frames. FFmpeg must produce 192,000 mono signed 16-bit samples. At the proposed 64 kHz clock, 480 samples represent 7.5 ms. The script sets this clock explicitly.

The script routes the PCM through a virtual source to a consumer while a second player sends stereo silence to a virtual sink on a temporary PipeWire server. It verifies both consumers receive bytes and all four nodes run concurrently. This tests the desktop audio path. Real Bluetooth timing, speech quality and simultaneous playback on the headset remain unverified. The installed binaries never start this experiment. No Bluetooth traffic, microphone recording or changes to the desktop audio session are involved.

## Decision

Keep the microphone experimental. Before offering it in Plasma, verify a consenting Pro 2 session with model and firmware recorded locally. Check codec negotiation, timestamp continuity, jitter, dropped frames, latency and intelligible speech while stereo output remains active. Require visible capture state, explicit consent, teardown on disconnect or suspend and a reliable return to the original audio route. Stop if it requires impersonating another host or changing system Bluetooth settings.

## KDE Connect

KDE Connect's Run Commands plugin can invoke a fixed local command from a paired phone. The package test invokes the two fixed shell commands in a temporary home and verifies release and reconnection on a private D-Bus demo. This simulates the computer end of the interaction. The KDE Connect plugin and phone are outside that test. An optional command `"$HOME/.local/bin/plasmapods-cli" disconnect` releases the current pair from the computer. A separate `"$HOME/.local/bin/plasmapods-cli" connect` requests reconnection when just one offline pair is selected. Configure only on a trusted device. Each command targets the pair selected at invocation. With multiple offline pairs, choose one in Plasma.

Phone-side connection still needs a user action. No remote commands are installed, no keys are exchanged with the phone, and there is no automatic handoff or multipoint support. The phone integration has not been exercised on a physical device.
