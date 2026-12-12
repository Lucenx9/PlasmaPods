# PlasmaPods 0.1

Rust service for Linux and native Plasma 6 widget. The main view includes battery rings, listening modes, the adaptive slider, Conversation Awareness, Auto Pause and volume. Settings show device status and supported controls. Use the paired earbuds icon (Coppia) at 22 logical pixels. See the original designs on `prototype/plasma`.

Support English and Italian throughout the widget. Follow the system language by default, fall back to English and save explicit language choices outside demo mode.

Run one instance per session. The demo must never open Bluetooth. Connect only to paired devices. Keep unknown readings distinct from zero or off. Leave audio profiles unchanged. Keep hardware checks separate from automated tests.
