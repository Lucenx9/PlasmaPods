# PlasmaPods

- **Session** — A control connection to one paired device. Closing it clears live AACP readings and discharge estimates.
- **Battery history** — Optional per-pair snapshots stored locally until erased or aged out of the 48-sample window.
- **Nearby reading** — A timestamped BLE observation retained in memory for up to 15 minutes. It cannot grant access to controls.
- **Listening profile** — A per-pair set of confirmed listening settings, optionally assigned to an audio application.
- **Connected** — BlueZ has connected the device. Hardware controls become available after a valid AACP response.
- **AACP** — The protocol that carries AirPods notifications and settings over L2CAP.
- **Listening mode** — Off, Noise Cancellation, Transparency or Adaptive.
- **Audio card** — The device PulseAudio or PipeWire Pulse lists for a pair. It can have no **Output**, for example when its profile is Off.
- **Output** — The audio sink that PulseAudio or PipeWire Pulse associates with the AirPods.
- **Reading** — The latest value the AirPods or the **Output** report for a setting. A reading does not say which command it answers. _Avoid_: report, readback, device report.
- **Pending edit** — An explicit choice sent for a setting that no matching **Reading** has settled yet. When the wait for a reading runs out it stays pending as unconfirmed. It ends when a reading settles it, the command is rejected, the session resets (except for a [permission](docs/adr/0002-session-owns-pending-edits.md#permissions)) or, for the listening mode, a newer choice replaces it. _Avoid_: submission, sent hint, draft, request.
- **Warning** — A problem the panel shows for as long as its cause lasts, even after the **Session** that met it closes. A rejected command is not a warning.
