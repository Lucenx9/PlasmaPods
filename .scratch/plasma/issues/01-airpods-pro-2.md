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
8. Check all supported languages, including the connection card, the notification that replaces it without the widget, and the saved preference after login.
9. Put both earbuds in the case and close it. When Bluetooth disconnects, check that the widget goes offline without a control channel error. Record any delay between channel closure and the BlueZ disconnect event.
10. If the media control connection drops while Bluetooth stays connected, check that the controls remain available and no new connection card or notification appears.
11. Check that diagnostics report a model number within a few seconds. Check firmware and the explicit serial display privately. Verify that closing settings hides it. If testing rename, confirm the new name after reconnecting.
12. With Resume enabled, test reinsertion within 30 seconds. Repeat after manually pausing and moving the stream to speakers. Playback must remain stopped in those two cases.
13. With Conversation Awareness enabled, select a volume cap and speak. Check recovery after speech and that a manual volume change wins. Check double and triple presses only if native track skipping is absent.
14. Record the original controls before trying changes. Verify the mode cycle on the stem, press speed, volume swipe interval, tone level and call actions. Restore the original values and report any setting that remains unconfirmed.
15. Check alerts as each earbud discharges through 20%, 10% and 5%. Verify the two wearing states in Settings when only one earbud is in the case. Primary and secondary roles can swap.
16. Assign a shortcut after logging in. Confirm one on-screen notification for a mode change and none for the initial reading. Try the next mode, Conversation Awareness, connect and disconnect shortcuts, then hold each key for two seconds. Select the AirPods output explicitly and check the default in Plasma.
17. Save a listening preset and make a manual change. If only AACP reconnects, the manual change should remain. A full Bluetooth reconnect should restore the saved settings. Disable restoration when done.
18. If testing sharing, check the battery monitor before and after enabling it and after disconnecting. Note whether BlueZ already provides a level and whether UPower displays a reading.
19. If testing proximity, leave automatic connection off first. Confirm KWallet enrollment, check available readings while disconnected and repeat after suspend. With automatic connection enabled, check that disconnecting in KDE does not immediately reconnect. Disable proximity and verify removal in KWallet. Never share keys or raw advertisements.
20. For optimized charging, verify the level remains visible and the limit switch stays hidden on Pro 2. Compare firmware versions privately. Do not share names, addresses or serials.
21. Check pause on last removal with one local player. Try relative volume during speech and pause during speech separately. Verify that manually paused or rerouted playback stays stopped.
22. Save a profile, bind it to a local audio app, then start playback. Make a manual change. It should survive continued playback and a brief overlap with another app. Remove the rule and delete the test profile.
23. With proximity enabled, try the optional case animation while disconnected. Look for an observed closed-to-open transition. Confirm offline readings show their time, expire after 15 minutes and clear on opt-out.
24. If testing history, observe the same discharge for at least 15 minutes and three percentage points. Check each estimate against actual use. Disable history and verify deletion. Check that the CLI diagnostics omit history, app IDs and personal identifiers.
25. With automatic connection enabled, close the AirPods in the case for a few seconds, reopen it within 90 seconds and check that they are still disconnected. Put one in and check that it connects. Disconnect in KDE while wearing both and check that nothing reconnects for three minutes, even after taking both out for a few seconds. If it does while you sit still, note whether 90 seconds passed without a report, which counts as a new sighting. Take both out for more than 10 seconds, put one in and check that it connects. Repeat while a phone is playing through the pair and check that it stays on the phone.
26. With nothing playing, record one minute with PlasmaPods HD while speaking continuously. Check that `pactl list short sinks` shows the AirPods as RUNNING throughout and SUSPENDED a few seconds after the recording ends, and that no words are missing. Compare with a recording made while music plays. Check that both ears play afterwards.
27. While an app records from PlasmaPods HD, press the stem once. Check that the recording goes silent, that Plasma shows **Microphone muted** and that music does not pause or start. Press again and check that the voice returns. Stop recording, wait 15 seconds and check that a press plays and pauses music again. With track changes on the stem enabled, check that two presses still skip a track while recording. Then set a single press to end calls and repeat the first check with two presses, which now mute instead of skipping.
28. With automatic gain off in the app, compare a quiet phrase and a loud phrase at the same input volume before and after the HD voice boost. Check for louder quiet speech, audible background noise and distortion on peaks. Record only the levels and observations here.
29. Check that the active control channel stays usable during a Bluetooth scan. With two physical pairs, switch audio between them and check which pair receives each command.
