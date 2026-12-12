# Verify on physical AirPods Pro 2

Status: ready-for-human

Record the BlueZ, Plasma and AirPods firmware versions before claiming hardware compatibility. Omit addresses and other personal data. Only use anonymized protocol samples for automated tests.

1. Start the service with Bluetooth off, then enable it and connect from Plasma. Check that the L2CAP channel becomes available.
2. Compare the three battery levels with a recent reading. Check partial case reports and unavailable readings.
3. Switch modes from both the panel and the stem. Try one and two earbuds and a configuration with Off disabled.
4. Check both ends of the adaptive slider, all three press durations and Conversation Awareness.
5. Check volume and pause with native apps, Spotify Flatpak and a browser. Switch the default output and test mixed routes. Other output profiles and codecs should stay unchanged.
6. Disconnect, reconnect, suspend and resume. Check for stale readings, duplicate services, repeated notifications and connection delays.
7. Log out and back in while the systemd user manager is still active. Check that the service starts and the icon reappears after connection.
8. Check both languages, including the connection notification and the saved preference after login.
9. Put both earbuds in the case and close it. When Bluetooth disconnects, check that the widget goes offline without a control channel error. Record any delay between channel closure and the BlueZ disconnect event.
10. If the media control connection drops while Bluetooth stays connected, check that the controls remain available and no new connection notification appears.
11. Check that diagnostics report a model number within a few seconds. Check firmware and the explicit serial display privately. Verify that closing settings hides it. If testing rename, confirm the new name after reconnecting.
12. With Resume enabled, test reinsertion within 30 seconds. Repeat after manually pausing and moving the stream to speakers. Playback must remain stopped in those two cases.
13. With Conversation Awareness enabled, select a volume cap and speak. Check recovery after speech and that a manual volume change wins. Check double and triple presses only if native track skipping is absent.
