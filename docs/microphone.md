# High-quality microphone feasibility

[LibrePods proposal 655](https://github.com/librepods-org/librepods/pull/655) describes an additional AAC-ELD microphone stream during stereo playback. The packet format, decoder configuration and clock in this experiment are hypotheses for AirPods Pro 2. See [NOTICE](../NOTICE) for the source revision.

## Reproducible experiment

Run `./scripts/mic-lab` with FFmpeg, PipeWire tools and jq installed. The Rust example parses synthetic type 0x58 packets with two access units each. A temporary FLV stream carries the AAC configuration and 400 silent frames. FFmpeg must produce 192,000 mono signed 16-bit samples. At the proposed 64 kHz clock, 480 samples represent 7.5 ms. The script sets this clock explicitly.

The script supplies that PCM to pw-cat on a temporary PipeWire server and checks that an Audio/Source node appears. It runs without a session manager or a consumer. It proves decoding of this synthetic fixture and source registration. It cannot establish real packet timing, delivery to an application, speech quality or simultaneous stereo playback. The installed binaries never start this experiment. No Bluetooth traffic, microphone recording or changes to the desktop audio session are involved.

## Decision

Keep the microphone experimental. Before offering it in Plasma, verify a consenting Pro 2 session with model and firmware recorded locally. Check codec negotiation, timestamp continuity, jitter, dropped frames, latency and intelligible speech while stereo output remains active. Require visible capture state, explicit consent, teardown on disconnect or suspend and a reliable return to the original audio route. Stop if it requires impersonating another host or changing system Bluetooth settings.

## KDE Connect

KDE Connect's Run Commands plugin can invoke a fixed local command from a paired phone. The installed CLI issues normal pair-scoped D-Bus requests, also exercised in the private demo. An optional command `"$HOME/.local/bin/plasmapods-cli" disconnect` releases the current pair from the computer. A separate `"$HOME/.local/bin/plasmapods-cli" connect` requests reconnection when just one offline pair is selected. Configure only on a trusted device. Each command targets the pair selected at invocation. With multiple offline pairs, choose one in Plasma.

Phone-side connection still needs a user action. No remote commands are installed, no keys are exchanged with the phone, and there is no automatic handoff or multipoint support. The phone integration has not been exercised on a physical device.
