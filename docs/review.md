# PlasmaPods review notes

These findings describe the initial implementation at `6846a3b` and the fixes that followed. [Hardware verification](../.scratch/plasma/issues/01-airpods-pro-2.md) is still open.

## Standards

- **Control readiness.** The glossary requires a valid AACP response before enabling hardware controls. The service previously accepted volume and mute commands while synchronizing. It now guards hardware commands and permits disconnecting.
- **Demo behavior.** The demo accepted volume changes after disconnecting. A D-Bus test now covers the offline guard.
- **Mode rules.** The one-earbud message duplicated a rule from Rust. The widget now uses the list of available modes published by the service.

## Spec

- **High priority.** Running tests directly could reach a real D-Bus service. Each test script starts a private bus. Widget tests also check that the service is in demo mode.
- **Medium priority.** Missing settings appeared as disabled switches or a 50% slider value. The widget now displays unknown states explicitly.
- **Medium priority.** The service treated outgoing settings as device reports. It now keeps sent values separate until the AirPods report a value. Tests include a disagreement between request and response.
- **Medium priority.** Auto Pause used the default output and could pause speakers. It now checks active streams on the AirPods output. Tests cover mixed and suspended streams.

The main issue among three standards findings was premature access to hardware controls. Test isolation was the most serious of four specification findings.

## Second review of `a98b683`

| Finding | Change and verification |
|---|---|
| Adaptive slider direction | This version used `100 - value` in both directions, following [LibrePods Android](https://github.com/librepods-org/librepods/blob/672e65ad36eebf21ff1c1a508066f9197ee56d17/android/app/src/main/java/me/kavishdevar/librepods/screens/AdaptiveStrengthScreen.kt#L71-L122). The [current slider](compatibility.md#adaptive-audio) follows macOS 27 and uses the reported level directly. |
| Separate audio processes | Tests simulate MPRIS, a portal application ID, a child process and mixed routes. Matching depends on available metadata. |
| Logging back in | The graphical session starts and stops the service. The unit and activation link were checked in a temporary profile. |
| Mode confirmation and errors | Ignore duplicate requests and honor the latest reported mode. Unrelated updates preserve D-Bus errors. |
| Batteries | Update only reported components. Tests cover unavailable readings and truncated frames. |
| L2CAP readiness | Wait up to ten seconds for a valid channel before the handshake. Retry sends on ENOTCONN and cancel setup on disconnection. Hardware testing is pending. |
| Notifications and multiple pairs | Limit repeated alerts and use Plasma’s Bluetooth settings when the choice is ambiguous. |
| Polling and tests | BlueZ events use a persistent connection. An isolated bus verifies changes and connection identity. Rust tests cover synchronization, timeout, reconnection and pause. |

Press duration labels await hardware verification. Conversation Awareness configures the AirPods without automatically changing system volume.

## Panel and pair selection review of `f544803`

| Finding | Change and verification |
|---|---|
| A nearby device disappears during a scan | The private BlueZ fixture removes a device during the pairing and connection reads. The service skips missing objects. An active session keeps the previous list on discovery errors and retries without blocking socket reads. |
| Repeated selection | Selecting the active pair leaves the session unchanged. The D-Bus demo checks that the current volume survives. |
| Interrupted settings write | Use a fresh private file in the settings directory, sync it and atomically replace the destination. The offline test leaves a stale temporary file and checks the new file permissions and persisted language. |
| Bluetooth alias changes | The active title follows an alias change. A Rust test covers a failed refresh, reordering, renaming and disconnection. |

The tests use synthetic device events and state. An active Bluetooth control channel during a scan and switching audio between two physical pairs remain unverified.
