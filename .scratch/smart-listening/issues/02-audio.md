# Removal and conversation

Status: resolved

Blocked by: None

Offer last removal and relative or paused conversations with safe local playback recovery.

- [x] Verify the behavior with isolated checks or documented evidence.
- [x] Record findings and limits.

## Comments

Auto Pause can wait for the last AirPod. Conversation volume can be a cap or a percentage of the original volume. The second speech stage still applies 60% of the chosen value. A separate pause option works with the volume set to Unchanged and has its own resume opt-in.

Automatic pause requires one active stream on the selected output and a single matching local MPRIS owner. A stem press can still select a single player while a notification overlaps. The service monitors playback status changes during the 30-second resume window. KDE Connect aliases and known proxies are excluded. Resume requires confirmation of Pause, the same player and stream, no active audio, and a return within 30 seconds. A slow status update, a missing end report or a destroyed stream can leave playback paused. MPRIS and PulseAudio report separate snapshots, so changes between checks remain possible.

The isolated PulseAudio and private-bus MPRIS tests cover relative levels, late updates, ignored pauses, cancellation, ambiguous sources and remote aliases. The Qt test exercises the choices in English and Italian on the demo service. No live audio, Bluetooth hardware or user settings were used.
