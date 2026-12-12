# PlasmaPods on Plasma 6

AirPods Pro 2 are the first target device. The Rust service owns the Bluetooth session. The Kirigami widget reads state and sends commands over the session bus. Restarting Plasma leaves the service running. The demo uses the same D-Bus interface without opening Bluetooth.

The main view uses the battery rings from design A. Settings use the compact bars from design C. The paired earbuds icon (Coppia) is 22 logical pixels when space permits. The `prototype/plasma` branch preserves the original Italian design studies.

BlueZ manages pairing and audio connections. PlasmaPods does not restart WirePlumber, force a codec or turn the radio on. Losing the control channel must leave audio playback intact.
