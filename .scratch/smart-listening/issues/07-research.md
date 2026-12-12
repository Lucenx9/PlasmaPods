# Audio input and transfer

Status: resolved

Blocked by: None

Check the upstream experimental audio path and KDE Connect options, document constraints and try an isolated audio proof.

- [x] Verify the behavior with isolated checks or documented evidence.
- [x] Record findings and limits.

## Comments

See docs/microphone.md. The offline lab decodes 400 synthetic AAC-ELD frames and checks simultaneous mono delivery and stereo playback with an isolated PipeWire daemon. A private D-Bus demo covers the commands for manual KDE Connect release and reconnect. Real speech, simultaneous listening and actual phone-side transfer remain unverified. Neither feature configures the live desktop.
