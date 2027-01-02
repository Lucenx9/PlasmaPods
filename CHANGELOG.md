# Changelog

All notable changes to PlasmaPods are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Compare startup time and quiet gaps on two HD microphone runs with `./scripts/mic-benchmark` ([#665](https://github.com/Lucenx9/PlasmaPods/pull/665)).

### Fixed

- When the audio output returns during a conversation, a repeated speech signal can now update the volume reduction before PlasmaPods identifies the AirPods again ([#671](https://github.com/Lucenx9/PlasmaPods/pull/671)).
- The HD microphone avoids a gap at the start of a recording when PipeWire starts reading late, including at 4,096 frames and 44.1 kHz ([#668](https://github.com/Lucenx9/PlasmaPods/pull/668)).
- When the AirPods audio output changes and the mixer cannot report the default, you can still choose the new output as default ([#667](https://github.com/Lucenx9/PlasmaPods/pull/667)).
- The mixer now shows the HD microphone’s mute when the input returns and clears it when the mute expires, even before an app records again ([#666](https://github.com/Lucenx9/PlasmaPods/pull/666)).
- The HD microphone stays connected when the first audio block or more than eight consecutive blocks arrive damaged, and retries if the damage persists ([#663](https://github.com/Lucenx9/PlasmaPods/pull/663)).
- After a service restart, the widget no longer sends delayed commands to the new service, even when the same AirPods reconnect ([#673](https://github.com/Lucenx9/PlasmaPods/pull/673)).
- If Conversation Awareness starts while the AirPods output is missing, the volume now lowers when that output returns, including after a control-channel reconnect or a headset profile in between, unless you change the volume, HD recording starts, or the AirPods already reported the end of speech ([#662](https://github.com/Lucenx9/PlasmaPods/pull/662)).
- If the playback check fails or times out when you put an AirPod in its case, putting it back in your ear no longer restarts the music ([#659](https://github.com/Lucenx9/PlasmaPods/pull/659)).
- After you remove the last app rule and link a new one, the first app check respects any listening mode you chose after linking ([#674](https://github.com/Lucenx9/PlasmaPods/pull/674)).
- Music resumes after a long conversation when the AirPods report continued speech before PlasmaPods identifies the model again after a control channel reconnect ([#658](https://github.com/Lucenx9/PlasmaPods/pull/658)).
- Music resumes after a long conversation even if the control channel reconnects again between the end of speech and the first report that the AirPods are still in ear ([#657](https://github.com/Lucenx9/PlasmaPods/pull/657)).
- PlasmaPods treats a WirePlumber loopback output as unavailable when audio cards for the same AirPods report conflicting or missing stereo information ([#656](https://github.com/Lucenx9/PlasmaPods/pull/656)).
- Conversation Awareness leaves call volume alone when the mixer reports a headset profile with two channels or conflicting Bluetooth profiles ([#672](https://github.com/Lucenx9/PlasmaPods/pull/672)).

### Changed

- After an HD call, PlasmaPods can restore stereo sooner when the AirPods confirm both microphone start and stop ([#664](https://github.com/Lucenx9/PlasmaPods/pull/664)).

## [0.1.0-beta.10] - 2027-01-01

### Added

- Scroll on the panel icon to adjust your AirPods’ volume with Plasma’s on-screen display, and middle-click to cycle listening modes (or mute on models without noise control) ([#587](https://github.com/Lucenx9/PlasmaPods/pull/587)).

### Changed

- **About and updates** puts the update status above the check button, lists automatic updates and the last check below it, and wraps long version numbers ([#652](https://github.com/Lucenx9/PlasmaPods/pull/652)).
- **Device and diagnostics** keeps the AirPods name and model in view, shows each earbud’s position on its own row and lets you select the report command to copy it ([#651](https://github.com/Lucenx9/PlasmaPods/pull/651)).
- On new installations, your media gets quieter when Conversation Awareness hears you speak. This includes existing installations where you never changed a setting. Saved settings stay as they are. To turn it off, choose **Unchanged** under **During conversations** ([#642](https://github.com/Lucenx9/PlasmaPods/pull/642)).
- After **Pause playback**, your media resumes when the conversation ends, even if you talked for more than 30 seconds. PlasmaPods stops waiting five minutes after your AirPods last reported speech. Turn on **Resume when the conversation ends** to use it ([#643](https://github.com/Lucenx9/PlasmaPods/pull/643)).
- Listening profiles distinguish applying a profile from replacing it with current settings. App controls appear after saving, and audio and setup options have shorter explanations ([#614](https://github.com/Lucenx9/PlasmaPods/pull/614)).
- Connection details line up with the AirPods name, controls stay together when battery gauges are absent, and Connect lines up across disconnected pairs ([#613](https://github.com/Lucenx9/PlasmaPods/pull/613)).
- Icons for noise control, Conversation Awareness, the default audio output and battery settings are easier to tell apart on light and dark themes ([#612](https://github.com/Lucenx9/PlasmaPods/pull/612)).
- The AirPods name stays in place with one or more pairs, connection details have more room, and the volume slider sits farther from the default output button ([#611](https://github.com/Lucenx9/PlasmaPods/pull/611)).
- Charging bolts are easier to see and sit beside the matching AirPod or case name in Settings ([#610](https://github.com/Lucenx9/PlasmaPods/pull/610)).
- The pair selector arrow sits next to the AirPods name, and the selected listening mode icon and off switches stand out more clearly ([#609](https://github.com/Lucenx9/PlasmaPods/pull/609)).
- When you choose how playback changes during conversations, the widget shows where to turn on Conversation Awareness if it’s off ([#608](https://github.com/Lucenx9/PlasmaPods/pull/608)).
- While PlasmaPods checks for paired devices, you can change the language, toggle the panel battery percentage or dismiss setup unless a device command is ahead of you ([#600](https://github.com/Lucenx9/PlasmaPods/pull/600)).
- In Adaptive mode, move the slider left to hear more of your surroundings or right for more noise reduction. Your saved level stays the same ([#589](https://github.com/Lucenx9/PlasmaPods/pull/589)).
- Changing AirPods settings or renaming your AirPods no longer shows a “sent” message. Errors remain visible ([#615](https://github.com/Lucenx9/PlasmaPods/pull/615)).
- AirPods switches show only their name and state, and one click always turns them on or off. **Allow Off Mode** and **Noise Cancellation with One AirPod** unlock their listening modes at once instead of waiting for a confirmation that many AirPods never send. The “unconfirmed” and “Waiting for AirPods…” messages and **Refresh controls** are gone ([#631](https://github.com/Lucenx9/PlasmaPods/pull/631)).
- The panel tooltip updates faster when many pairs have nearby battery readings enabled ([#598](https://github.com/Lucenx9/PlasmaPods/pull/598)).

### Removed

- The microphone shortcut next to **Back** in Settings. **Turn off HD** is still available in **Audio and playback** and on the main panel during capture and standby ([#650](https://github.com/Lucenx9/PlasmaPods/pull/650)).
- **Personalized Volume**, because it never changed the volume on Linux. AirPods leave that to Apple devices, so they keep the setting your Apple device chose. Listening profiles skip it ([#632](https://github.com/Lucenx9/PlasmaPods/pull/632)).

### Fixed

- New pairs no longer inherit a conversation volume limit from an invalid global pause setting ([#647](https://github.com/Lucenx9/PlasmaPods/pull/647)).
- The HD microphone has one mute in Plasma and PlasmaPods. Muting it in Plasma’s volume applet or with the microphone mute key now shows in the widget, and PlasmaPods no longer says it is on while Plasma still mutes it ([#644](https://github.com/Lucenx9/PlasmaPods/pull/644), [#649](https://github.com/Lucenx9/PlasmaPods/pull/649)).
- The HD microphone appears in Plasma’s volume applet, so you can adjust its input level there without turning on **Show virtual devices** ([#640](https://github.com/Lucenx9/PlasmaPods/pull/640)).
- On AirPods 5, the HD microphone stops one minute after a recording even while music plays, because music can sound worse for as long as it transmits. Expect one short gap in the sound when it stops ([#646](https://github.com/Lucenx9/PlasmaPods/pull/646)).
- **Single press on a call** shows what your AirPods use when they report it in a second format, seen on AirPods Pro 1 ([#636](https://github.com/Lucenx9/PlasmaPods/pull/636)).
- The volume stays low for the whole conversation. It used to come back after one minute of talking without a pause ([#639](https://github.com/Lucenx9/PlasmaPods/pull/639)).
- PlasmaPods no longer tells your AirPods that it can adjust Personalized Volume. In LibrePods, the same message could leave AirPods Pro 2 stuck at full volume ([#634](https://github.com/Lucenx9/PlasmaPods/pull/634)).
- When the volume changes during a conversation, the latest listening mode appears once after Plasma’s volume bar clears ([#630](https://github.com/Lucenx9/PlasmaPods/pull/630)).
- A damaged list of values in a pair’s preferences can no longer turn on proximity, battery sharing or microphone features. The service leaves the file untouched until it is repaired ([#618](https://github.com/Lucenx9/PlasmaPods/pull/618)).
- After you change listening mode manually, linking the playing app to a profile now applies it without making you switch apps first ([#648](https://github.com/Lucenx9/PlasmaPods/pull/648)).
- Listening profiles can identify the playing app when another app on the same AirPods output is muted ([#623](https://github.com/Lucenx9/PlasmaPods/pull/623)).
- Editing a profile’s application ID keeps your draft if another widget or the CLI changes the saved rule ([#606](https://github.com/Lucenx9/PlasmaPods/pull/606)).
- With an older service, a new application ID draft survives another client replacing or unlinking the app before the previous save appears ([#624](https://github.com/Lucenx9/PlasmaPods/pull/624)).
- The widget shows the correct volume, mute and default output when the mixer immediately undoes your change ([#604](https://github.com/Lucenx9/PlasmaPods/pull/604)).
- Clicking a slider without changing the displayed percentage no longer overwrites a new volume, tone or adaptive level reading ([#617](https://github.com/Lucenx9/PlasmaPods/pull/617)).
- After you change the AirPods name back, a later rename elsewhere clears the waiting message even if the service replies late ([#602](https://github.com/Lucenx9/PlasmaPods/pull/602)).
- After a failed rename, the widget no longer offers to resend the current AirPods name ([#621](https://github.com/Lucenx9/PlasmaPods/pull/621)).
- **Tone volume** starts at 15%, the lowest level AirPods accept. Lower choices used to appear in the widget while the AirPods kept the previous level. Without a report it shows 80%, the level seen on AirPods Pro ([#637](https://github.com/Lucenx9/PlasmaPods/pull/637)).
- Holding **Show serial numbers** while a previous request completes no longer hides the result on release ([#626](https://github.com/Lucenx9/PlasmaPods/pull/626)).
- Volume, automatic pause, app profiles and the HD microphone find your AirPods’ output on systems with WirePlumber 0.5.13, such as Ubuntu 26.04 ([#586](https://github.com/Lucenx9/PlasmaPods/pull/586)).
- If the audio server temporarily cannot report the default output, the widget checks again even when no other mixer setting changes ([#603](https://github.com/Lucenx9/PlasmaPods/pull/603)).
- A rejected retry no longer undoes a successful request to forget automatic HD microphone activation when an older update arrives late ([#620](https://github.com/Lucenx9/PlasmaPods/pull/620)).
- Releasing **Unlink app** after a new assignment is rejected no longer removes the previous app from the profile ([#628](https://github.com/Lucenx9/PlasmaPods/pull/628)).
- Turning off proximity for a pair hides its cached battery levels and case opening alert throughout the widget ([#605](https://github.com/Lucenx9/PlasmaPods/pull/605)).
- With an older service, quickly turning proximity off and back on now shows that automatic connection and the case popup were reset ([#627](https://github.com/Lucenx9/PlasmaPods/pull/627)).
- A damaged application ID in one listening profile no longer prevents loading preferences or removing another profile’s rule ([#607](https://github.com/Lucenx9/PlasmaPods/pull/607)).
- A damaged listening profile no longer blocks saving other settings or creates an unintended app rule ([#616](https://github.com/Lucenx9/PlasmaPods/pull/616)).
- If a settings file links the same app to multiple listening profiles, automatic activation waits until only one link remains. You can still apply either profile manually ([#625](https://github.com/Lucenx9/PlasmaPods/pull/625)).

### Security

- Updated the D-Bus library to a version without a deadlock that could stop a service from answering. PlasmaPods does not appear to be affected ([#641](https://github.com/Lucenx9/PlasmaPods/pull/641)).

## [0.1.0-beta.9] - 2026-12-30

### Added

- Add Linux ARM64 support to the terminal and KDE Store installers, with signed updates for your account or through APT, DNF and Pacman ([#529](https://github.com/Lucenx9/PlasmaPods/pull/529)).
- See whether your AirPods are the system’s default audio output and set them as the default above the volume slider ([#528](https://github.com/Lucenx9/PlasmaPods/pull/528)).
- On AirPods 1–3, Pro 1 and Max 1, you can try the HD microphone for one connection and see whether PlasmaPods receives regular HD or dictation audio ([#522](https://github.com/Lucenx9/PlasmaPods/pull/522)).
- The panel shows what the HD microphone is doing, including when it stays on between recordings, next to **Turn off HD** ([#517](https://github.com/Lucenx9/PlasmaPods/pull/517)).
- With nearby auto-connect enabled, PlasmaPods can reconnect after a Bluetooth timeout while you are wearing your AirPods ([#515](https://github.com/Lucenx9/PlasmaPods/pull/515)).
- With dictation enabled, the HD input advertises the name and Bluetooth card ID that Superwhisper looks for ([#472](https://github.com/Lucenx9/PlasmaPods/pull/472)).
- You can try the AirPods dictation stream for Superwhisper with a separate opt-in for each pair. The HD input switches back to regular HD if dictation is unavailable ([#451](https://github.com/Lucenx9/PlasmaPods/pull/451)).
- You can ask PlasmaPods to make HD the system default input each time you enable it for these AirPods ([#450](https://github.com/Lucenx9/PlasmaPods/pull/450)).
- You can keep the HD microphone on for 60 seconds between recordings and while playback continues on these AirPods. The indicator stays on and PlasmaPods discards audio until an app listens again ([#449](https://github.com/Lucenx9/PlasmaPods/pull/449)).
- With **Connect automatically when nearby** on, PlasmaPods also tries to connect your AirPods when you put them on, for example if the attempt when you opened the case failed. If you disconnected them while wearing them, take both out for 10 seconds or put them in the case first ([#440](https://github.com/Lucenx9/PlasmaPods/pull/440)).
- Mute the HD microphone during a call by pressing the stem once, as on Apple devices, on AirPods that report the press. The widget has a switch too, and Plasma shows the change on screen ([#445](https://github.com/Lucenx9/PlasmaPods/pull/445)).
- Microphone diagnostics now include time to the first audio block, dropped packets, gaps and decoder errors ([#474](https://github.com/Lucenx9/PlasmaPods/pull/474)).

### Changed

- The widget updates pair names faster when many AirPods are paired and the connected pair reports a different name from its Bluetooth alias ([#538](https://github.com/Lucenx9/PlasmaPods/pull/538)).
- PlasmaPods can find your AirPods sooner when Bluetooth lists many devices ([#540](https://github.com/Lucenx9/PlasmaPods/pull/540)).
- For new compatible AirPods, PlasmaPods enables the HD microphone automatically, asks to make it the default input and keeps it on for 60 seconds after recording and while playback continues. Saved choices stay unchanged. The main panel shows the microphone only during use and standby ([#533](https://github.com/Lucenx9/PlasmaPods/pull/533)).
- Settings and audio controls use clearer icons, and switches are easier to distinguish when off. Listening mode checkboxes move to one column when larger text needs more room ([#531](https://github.com/Lucenx9/PlasmaPods/pull/531)).
- Lists of up to 14 disconnected pairs load faster when you reopen the panel or return from **About and updates** ([#547](https://github.com/Lucenx9/PlasmaPods/pull/547)).
- Listening modes share one control and buttons show keyboard focus more clearly. Menus mark the current choice as you browse, and the microphone menu opens above its button when space is tight ([#530](https://github.com/Lucenx9/PlasmaPods/pull/530)).
- Battery history shows time left in hours and minutes below the chart and asks before deleting saved readings for a pair ([#524](https://github.com/Lucenx9/PlasmaPods/pull/524)).
- Set up or turn off the HD microphone directly in **Audio and playback**. Its status now appears beside the control, separate from the microphone side menu ([#516](https://github.com/Lucenx9/PlasmaPods/pull/516)).
- A smaller battery summary in AirPods Settings brings **Language** and **Disconnect AirPods** into view at the default text size ([#519](https://github.com/Lucenx9/PlasmaPods/pull/519)).
- Changing widget preferences in quick succession is faster when AirPods are disconnected or their controls are unavailable, especially on systems with many Bluetooth devices ([#553](https://github.com/Lucenx9/PlasmaPods/pull/553)).
- When disconnected, click a pair’s name to connect and use its three-dot menu to disable proximity or forget the pair ([#498](https://github.com/Lucenx9/PlasmaPods/pull/498)).
- First HD setup suggests keeping the microphone on for 60 seconds between recordings and while playback continues. Default input and Superwhisper dictation are under **Advanced options** ([#482](https://github.com/Lucenx9/PlasmaPods/pull/482)).
- The HD microphone now has one **Enable HD microphone** button. PlasmaPods tries to keep stereo when possible and respects previously saved headset switching preferences ([#454](https://github.com/Lucenx9/PlasmaPods/pull/454)).
- The HD microphone raises quiet speech by 14 dB and limits louder peaks to leave room for resampling ([#446](https://github.com/Lucenx9/PlasmaPods/pull/446)).
- If you opt in to Superwhisper dictation, PlasmaPods looks up the service and selects the Opus codec when you enable HD so the first recording can start sooner ([#461](https://github.com/Lucenx9/PlasmaPods/pull/461), [#470](https://github.com/Lucenx9/PlasmaPods/pull/470)).
- The HD microphone input carries the name of your AirPods, for example “AirPods Pro (PlasmaPods HD)”. If you make it the default input in Plasma’s sound settings, WirePlumber can make it the default again each time it returns ([#442](https://github.com/Lucenx9/PlasmaPods/pull/442)).
- Enabling the HD microphone now remembers your choice for later connections. Turn off **Remember this choice when these AirPods reconnect** first to use it for the current connection only ([#443](https://github.com/Lucenx9/PlasmaPods/pull/443)).
- The HD microphone and its silent playback stream now connect directly to PipeWire without requiring `pw-cat` or `stdbuf` ([#462](https://github.com/Lucenx9/PlasmaPods/pull/462)).
- While waiting for you to put an AirPod back in, HD checks for a stalled reader four times a second. Apps can ask WirePlumber 0.5.19 to keep the input ready between recordings ([#473](https://github.com/Lucenx9/PlasmaPods/pull/473)).
- The list of disconnected pairs uses less memory when it first opens. Each pair loads its confirmation dialog when you choose **Forget pair…** or when KWallet key removal needs attention ([#565](https://github.com/Lucenx9/PlasmaPods/pull/565)).

### Fixed

- Rerunning the installer restores a missing per-user update timer without turning daily checks back on for users who disabled them ([#583](https://github.com/Lucenx9/PlasmaPods/pull/583)).
- Volume and mute errors clear when the audio output disappears. A resolved output error no longer hides a delayed settings failure ([#578](https://github.com/Lucenx9/PlasmaPods/pull/578)).
- The connection and case battery cards now appear at the bottom right of the widget’s screen, clear of the Plasma panel ([#575](https://github.com/Lucenx9/PlasmaPods/pull/575)).
- When two pairs connect close together, a late reply from the widget no longer causes a second notification for a connection card you already saw ([#582](https://github.com/Lucenx9/PlasmaPods/pull/582)).
- Stem presses no longer wait for slow media players when your AirPods have no active audio streams or only remote ones ([#539](https://github.com/Lucenx9/PlasmaPods/pull/539)).
- After the controls reconnect, playback paused by Conversation Awareness now resumes when speech ends and stays paused after a cancellation, even before the model is identified ([#579](https://github.com/Lucenx9/PlasmaPods/pull/579)).
- Rerunning the installer repairs an empty update certificate and leaves masked systemd services and timers alone ([#571](https://github.com/Lucenx9/PlasmaPods/pull/571)).
- The Store setup button now responds across connection retries and cancels a held press if the action changes ([#566](https://github.com/Lucenx9/PlasmaPods/pull/566)).
- When you manage two offline pairs at once, a successful request for one pair no longer hides a failure on the other ([#563](https://github.com/Lucenx9/PlasmaPods/pull/563)).
- The pair picker now waits for the switch to appear in the widget before accepting another selection ([#580](https://github.com/Lucenx9/PlasmaPods/pull/580)).
- While Bluetooth connects, you can change the language, toggle the panel battery percentage or dismiss setup unless another device command is waiting ([#555](https://github.com/Lucenx9/PlasmaPods/pull/555)).
- Switches, checkboxes and sliders use the Plasma button accent. Switch knobs stay the same size in both positions, and slider handles stand out on light and dark themes ([#534](https://github.com/Lucenx9/PlasmaPods/pull/534)).
- Reduce gaps in HD microphone recordings when the service falls behind and play the first words sooner when an app reopens the input from standby ([#532](https://github.com/Lucenx9/PlasmaPods/pull/532)).
- When the PlasmaPods service starts after the widget, the widget reconnects without waiting up to 2.5 seconds for the next retry ([#541](https://github.com/Lucenx9/PlasmaPods/pull/541)).
- Changing the volume now leaves unequal stereo levels alone when the mixer cannot tell PlasmaPods which channel comes first ([#525](https://github.com/Lucenx9/PlasmaPods/pull/525)).
- Auto Pause no longer waits for unrelated media players when only a remote stream such as KDE Connect is playing through your AirPods ([#560](https://github.com/Lucenx9/PlasmaPods/pull/560)).
- PlasmaPods now shows the controls for AirPods Pro 2 (Lightning) that report A2618 or A2619 ([#520](https://github.com/Lucenx9/PlasmaPods/pull/520)).
- Changing preferences, switching pairs and disconnecting no longer pause for a second when PlasmaPods cannot open the AirPods control channel ([#551](https://github.com/Lucenx9/PlasmaPods/pull/551)).
- The Back button and page title stay visible when you scroll through AirPods Settings ([#523](https://github.com/Lucenx9/PlasmaPods/pull/523)).
- If your AirPods are connected and in your ears but their audio card is missing, PlasmaPods asks Bluetooth to restore audio after eight seconds ([#518](https://github.com/Lucenx9/PlasmaPods/pull/518)).
- The volume slider and switches stay in place while you wait for AirPods to confirm a listening mode change ([#521](https://github.com/Lucenx9/PlasmaPods/pull/521)).
- Superwhisper dictation retries automatically on a later recording after a temporary startup failure. The current recording stays on regular HD ([#514](https://github.com/Lucenx9/PlasmaPods/pull/514)).
- Invalid HD microphone preferences stay off without blocking settings for other AirPods ([#512](https://github.com/Lucenx9/PlasmaPods/pull/512)).
- Battery percentages stay centered when the charging icon appears or disappears on the case and connection cards and in nearby readings ([#511](https://github.com/Lucenx9/PlasmaPods/pull/511)).
- After a restart or reconnect, you can turn off **Show nearby AirPods** while the widget waits to identify the model. Turning it on requires a supported model ([#581](https://github.com/Lucenx9/PlasmaPods/pull/581)).
- An invalid saved language, conversation mode or volume no longer prevents PlasmaPods from loading and saving your other preferences ([#510](https://github.com/Lucenx9/PlasmaPods/pull/510)).
- You can still load and save your other preferences if a pinned preset or listening profile contains invalid settings ([#526](https://github.com/Lucenx9/PlasmaPods/pull/526)).
- An invalid microphone side in the settings file no longer prevents PlasmaPods from loading your other preferences ([#509](https://github.com/Lucenx9/PlasmaPods/pull/509)).
- Battery history keeps showing the time left after an hour of use when the oldest valid readings were less than a minute apart ([#508](https://github.com/Lucenx9/PlasmaPods/pull/508)).
- Battery history now counts readings less than a minute apart toward the three needed to estimate time left ([#505](https://github.com/Lucenx9/PlasmaPods/pull/505)).
- A pending connection notice from an interrupted session no longer leaks onto another already-connected pair ([#504](https://github.com/Lucenx9/PlasmaPods/pull/504)).
- Releasing a held pointer press on the AirPods picker after a pair switch or service restart closes its menu no longer selects the old pair ([#502](https://github.com/Lucenx9/PlasmaPods/pull/502)).
- Holding the panel mute button while output mute changes externally now cancels the press instead of undoing the external change ([#503](https://github.com/Lucenx9/PlasmaPods/pull/503)).
- Hardware switches starting from a widget default now reverse immediately before the next status update arrives, and cancel a held press if an Off reading arrives mid-press ([#501](https://github.com/Lucenx9/PlasmaPods/pull/501)).
- Superwhisper dictation now stops cleanly if the PipeWire input stalls or closes, instead of disabling dictation and falling back to regular HD ([#499](https://github.com/Lucenx9/PlasmaPods/pull/499)).
- When PlasmaPods cannot save an HD standby opt-out for a new pair, forgetting another pair no longer discards it or offers HD standby again after the service restarts ([#500](https://github.com/Lucenx9/PlasmaPods/pull/500)).
- Turning off **Connection Notification** now closes the connection card and cancels any pending desktop notification for that pair ([#497](https://github.com/Lucenx9/PlasmaPods/pull/497)).
- Clicking or tapping the newest battery reading now keeps it selected when another reading arrives. Select it again to follow new readings ([#496](https://github.com/Lucenx9/PlasmaPods/pull/496)).
- Stem presses and Auto Pause can respond even when a media player is slow to report its display name ([#559](https://github.com/Lucenx9/PlasmaPods/pull/559)).
- Auto Pause keeps working when several unrelated media players fail to respond ([#493](https://github.com/Lucenx9/PlasmaPods/pull/493)).
- Long settings titles now wrap beside the microphone and Back buttons in narrow panels ([#491](https://github.com/Lucenx9/PlasmaPods/pull/491)).
- The HD microphone fades the last voice before a gap even when the audio runs out exactly between two reads, and after a quick mute and unmute, instead of cutting it off with a possible click ([#492](https://github.com/Lucenx9/PlasmaPods/pull/492)).
- The HD microphone reopens faster from standby, clears the previous recording’s tail and better tolerates delays that could cause brief gaps ([#490](https://github.com/Lucenx9/PlasmaPods/pull/490)).
- Superwhisper dictation fades out before a long gap and when it ends, instead of cutting the voice off with a possible click ([#489](https://github.com/Lucenx9/PlasmaPods/pull/489)).
- The HD microphone and Superwhisper dictation fade briefly into the silence that covers damaged or missing audio, instead of cutting the voice off with a possible click ([#488](https://github.com/Lucenx9/PlasmaPods/pull/488)).
- After you choose a noise control mode with the keyboard, the focus outline stays visible when the command finishes ([#487](https://github.com/Lucenx9/PlasmaPods/pull/487)).
- Scrolling over the tone volume, output volume or ambient noise slider now moves the page without changing the setting ([#486](https://github.com/Lucenx9/PlasmaPods/pull/486)).
- Changing how conversations affect playback closes the old volume menu and pauses percentage edits until the new mode is ready ([#485](https://github.com/Lucenx9/PlasmaPods/pull/485)).
- The Updates page stops polling and ignores clicks on Check for updates while the service restarts ([#494](https://github.com/Lucenx9/PlasmaPods/pull/494)).
- Switching or disconnecting AirPods no longer discards a change to the widget language or the battery percentage shown in the panel ([#484](https://github.com/Lucenx9/PlasmaPods/pull/484)).
- Regular HD keeps more speech in reserve so a late Bluetooth packet is less likely to interrupt a long call ([#476](https://github.com/Lucenx9/PlasmaPods/pull/476)).
- Fixed a Bluetooth discovery error that prevented AirPods Pro 3 from using Opus for Superwhisper dictation ([#475](https://github.com/Lucenx9/PlasmaPods/pull/475)).
- With 4,096-frame PipeWire cycles, regular HD leaves enough audio in reserve for late Bluetooth packets without dropping the next words ([#471](https://github.com/Lucenx9/PlasmaPods/pull/471)).
- The HD microphone no longer inserts brief gaps in speech when PipeWire requests 4,096 frames at 44.1 kHz and enough audio is ready ([#463](https://github.com/Lucenx9/PlasmaPods/pull/463)).
- If HD starts while you are pressing its menu item, releasing it no longer turns HD off and forgets the saved choice ([#455](https://github.com/Lucenx9/PlasmaPods/pull/455)).
- When KWallet finishes removing proximity keys, PlasmaPods now saves any HD microphone options you turned off while settings could not be saved ([#495](https://github.com/Lucenx9/PlasmaPods/pull/495)).
- Applying a profile that matches the current listening mode now clears the warning about an earlier mode change ([#480](https://github.com/Lucenx9/PlasmaPods/pull/480)).
- The warning for a failed automatic listening profile now clears when the AirPods match the settings PlasmaPods could apply, even if other readings are missing ([#527](https://github.com/Lucenx9/PlasmaPods/pull/527)).
- If a listening profile or its app rule changes while you hold a button, releasing it no longer acts on the changed profile ([#481](https://github.com/Lucenx9/PlasmaPods/pull/481)).
- During an HD call, PlasmaPods starts recovery after one second without an audio packet ([#460](https://github.com/Lucenx9/PlasmaPods/pull/460)).
- After HD audio resumes, speech keeps its timing if the next packet is lost or starts with a damaged block ([#513](https://github.com/Lucenx9/PlasmaPods/pull/513)).
- The HD microphone stays connected through up to eight consecutive damaged AAC blocks (60 ms) during a call ([#453](https://github.com/Lucenx9/PlasmaPods/pull/453), [#460](https://github.com/Lucenx9/PlasmaPods/pull/460)).
- In the demo, forgetting a pair now keeps the HD microphone options you turned back on for another pair ([#477](https://github.com/Lucenx9/PlasmaPods/pull/477)).
- If PlasmaPods cannot save your choice to forget automatic HD, the widget keeps Remember off for the current connection even when a status update arrives late ([#458](https://github.com/Lucenx9/PlasmaPods/pull/458)).
- Reopening the HD microphone no longer plays audio left in the Bluetooth socket by the previous recording ([#452](https://github.com/Lucenx9/PlasmaPods/pull/452)).
- If the dictation buffer fills at startup, the app now receives the newest speech instead of older audio from before it opened the input ([#465](https://github.com/Lucenx9/PlasmaPods/pull/465)).
- Dictation keeps delayed speech after a brief Bluetooth interruption and catches up while you speak ([#452](https://github.com/Lucenx9/PlasmaPods/pull/452)).
- HD microphone mute and unmute notices take priority over simultaneous listening mode changes and are discarded if the service disconnects before PlasmaPods can show them ([#464](https://github.com/Lucenx9/PlasmaPods/pull/464)).
- **Enable HD** works again for a single call with the Beta 4 service or earlier ([#456](https://github.com/Lucenx9/PlasmaPods/pull/456)).
- Listening mode buttons now leave room for their bold labels when you switch modes or languages ([#478](https://github.com/Lucenx9/PlasmaPods/pull/478)).
- The widget mentions FFmpeg again when HD fails with an older service that may need it ([#452](https://github.com/Lucenx9/PlasmaPods/pull/452)).
- Dictation stops using outdated Bluetooth handles when the AirPods signal a possible change during setup or recording ([#468](https://github.com/Lucenx9/PlasmaPods/pull/468)).
- Duplicate dictation frames no longer cut the opening short or delay the return to regular HD when audio stops ([#457](https://github.com/Lucenx9/PlasmaPods/pull/457)).
- If the AirPods send no audio, the HD microphone now tries up to three times on the same input, even on the first call ([#448](https://github.com/Lucenx9/PlasmaPods/pull/448)).
- When you change your mind about remembering HD several times before the widget updates, your last choice to forget it now sticks ([#459](https://github.com/Lucenx9/PlasmaPods/pull/459)).
- If the service rejects a retry after failing to save your HD opt-out, the widget now recognizes a newer HD choice saved from another widget ([#466](https://github.com/Lucenx9/PlasmaPods/pull/466)).
- The HD microphone now decodes audio inside PlasmaPods so that sound from a muted block cannot carry over into the next block when you unmute. Live capture no longer needs FFmpeg ([#447](https://github.com/Lucenx9/PlasmaPods/pull/447)).
- The HD microphone should no longer lose parts of your voice when nothing is playing. PlasmaPods keeps the AirPods' stereo output awake with silence while an app records ([#441](https://github.com/Lucenx9/PlasmaPods/pull/441)).
- The HD microphone softens clicks when a delayed packet leaves PipeWire short of audio and speech resumes ([#467](https://github.com/Lucenx9/PlasmaPods/pull/467)).
- After a brief Bluetooth dropout, the HD microphone no longer delays speech by filling the same gap with both PipeWire silence and repeated audio ([#469](https://github.com/Lucenx9/PlasmaPods/pull/469)).
- When Bluetooth drops up to 60 ms of HD microphone audio, PlasmaPods usually fills the gap with the last sound, so the voice no longer speeds up around it ([#444](https://github.com/Lucenx9/PlasmaPods/pull/444)).
- Keyboard focus on the AirPods selector is now visible even with themes that leave flat controls unchanged ([#479](https://github.com/Lucenx9/PlasmaPods/pull/479)).

### Security

- Updated the D-Bus library to prevent malformed local messages from disconnecting the service or exhausting its memory ([#548](https://github.com/Lucenx9/PlasmaPods/pull/548)).

## [0.1.0-beta.8] - 2026-12-25

### Added

- New keyboard shortcuts switch to the next listening mode, toggle Conversation Awareness, and connect or disconnect the AirPods. With **Show listening mode changes on screen** on, Plasma also shows when Conversation Awareness changes ([#433](https://github.com/Lucenx9/PlasmaPods/pull/433)).
- On a new setup, the panel offers **Set up** once your AirPods connect. One page gathers the options for battery sharing with Plasma, the case battery popup and auto-connect. They stay off until you turn them on ([#429](https://github.com/Lucenx9/PlasmaPods/pull/429)).
- Hover over the settings, back, mute or delete profile button or focus it with Tab to see what it does ([#400](https://github.com/Lucenx9/PlasmaPods/pull/400)).

### Changed

- **Low battery alerts** also warn at 5%, after the ones at 20% and 10% ([#430](https://github.com/Lucenx9/PlasmaPods/pull/430)).
- When your AirPods connect, a card on screen shows their name and battery levels instead of the “AirPods connected” notification. Turn it off with **Connection Notification**. You still get the notification if the widget is not in the panel or tray ([#434](https://github.com/Lucenx9/PlasmaPods/pull/434)).
- New installations start with **Low battery alerts** and **Show listening mode changes on screen** turned on, and so do existing ones where you never changed a setting. Saved settings stay as they are ([#431](https://github.com/Lucenx9/PlasmaPods/pull/431)).
- The press and hold options are named Standard, Shorter and Shortest, as on Apple devices. In Italian, the swipe interval options are Standard, Lungo and Più lungo ([#383](https://github.com/Lucenx9/PlasmaPods/pull/383)).

### Fixed

- When AirPods connect, the connection card now announces the newly connected pair’s name and current language to screen readers instead of the previous pair’s name or an empty name ([#437](https://github.com/Lucenx9/PlasmaPods/pull/437)).
- Hidden Conversation Awareness, Adaptive level, settings menu, AirPods controls and setup guide controls no longer keep keyboard focus or react to keys when a pair change, mode change or service restart hides them ([#436](https://github.com/Lucenx9/PlasmaPods/pull/436)).
- If you choose another listening mode after the first one times out, PlasmaPods no longer announces a late reply to the first choice while the new mode is pending ([#435](https://github.com/Lucenx9/PlasmaPods/pull/435)).
- In **AirPods controls**, the Tone volume percentage now updates to the new session's value instead of showing the canceled drag position if the pair changes or the service restarts while you hold the slider ([#428](https://github.com/Lucenx9/PlasmaPods/pull/428)).
- When an app reopens the HD microphone right after a call and the AirPods controls drop before audio starts, PlasmaPods still restarts playback so sound returns in both ears ([#427](https://github.com/Lucenx9/PlasmaPods/pull/427)).
- If FFmpeg exits before the HD microphone starts, PlasmaPods now reports HD as unavailable immediately instead of waiting six seconds and blaming missing audio from the AirPods ([#426](https://github.com/Lucenx9/PlasmaPods/pull/426)).
- Pending controls, drags, open menus, renames and dialogs now reset when the AirPods controls reconnect between two widget updates ([#425](https://github.com/Lucenx9/PlasmaPods/pull/425)).
- Saving a listening profile or pinning current settings for reconnects no longer saves the previous listening mode while a mode change is unconfirmed ([#424](https://github.com/Lucenx9/PlasmaPods/pull/424)).
- A per-user update killed before it has replaced every file no longer counts as installed. The next check repeats it, unless the widget folder itself went missing at that moment and you need to run the installer again. A later update, or removing PlasmaPods, now deletes the hidden folders left behind, about 15 MB each time ([#419](https://github.com/Lucenx9/PlasmaPods/pull/419), [#423](https://github.com/Lucenx9/PlasmaPods/pull/423)).
- With **During conversations** set to **Pause playback**, playback paused by speech resumes if the AirPods controls are lost for a moment while you speak. If Auto Pause handles an AirPod you took out meanwhile, playback waits until you put it back in ([#420](https://github.com/Lucenx9/PlasmaPods/pull/420), [#421](https://github.com/Lucenx9/PlasmaPods/pull/421)).
- Playback paused by taking out an AirPod still resumes when you put it back in within 30 seconds if the AirPods controls are lost or Bluetooth stops responding for a moment in between ([#416](https://github.com/Lucenx9/PlasmaPods/pull/416), [#417](https://github.com/Lucenx9/PlasmaPods/pull/417)).
- If turning off automatic HD microphone access cannot be saved, turning HD off or on for one session tries again. It used to report success without saving, so HD could turn itself back on after a restart ([#415](https://github.com/Lucenx9/PlasmaPods/pull/415)).
- When only the signal strength of nearby AirPods changes for 90 seconds, their next update no longer counts as a new arrival. It repeated the nearby notification and could reconnect AirPods you had disconnected in Plasma ([#412](https://github.com/Lucenx9/PlasmaPods/pull/412)).
- With **During conversations** set to **Pause playback**, taking out an AirPod while you speak no longer keeps playback paused if both resume options are on. It resumes when you put the AirPod back in and stays on for the rest of that conversation. If **Auto Pause** ignores the removal, it resumes at the end of the conversation ([#413](https://github.com/Lucenx9/PlasmaPods/pull/413), [#414](https://github.com/Lucenx9/PlasmaPods/pull/414)).
- Choosing **Connect** or a pair while auto-connect or Plasma is already connecting it no longer shows “Bluetooth connection failed” ([#411](https://github.com/Lucenx9/PlasmaPods/pull/411)).
- After you take out one AirPod and close the case, the battery popup no longer appears a second time when that AirPod sends an update ([#410](https://github.com/Lucenx9/PlasmaPods/pull/410)).
- With **During conversations** set to **Pause playback**, speaking after taking out an AirPod no longer keeps playback paused when you put it back in ([#409](https://github.com/Lucenx9/PlasmaPods/pull/409)).
- Choosing the option already in use for press speed, press and hold, swipe interval or a single press on a call no longer turns a confirmed setting into an unconfirmed one ([#408](https://github.com/Lucenx9/PlasmaPods/pull/408)).
- If a saved listening mode, a microphone side, a proximity key request or a battery history entry fails, its warning now stays until a retry succeeds. It used to disappear when the AirPods controls were lost for a moment ([#404](https://github.com/Lucenx9/PlasmaPods/pull/404)).
- Taking both AirPods out during a call no longer closes the HD microphone. The app keeps its input, and audio returns when you put one back in. If audio stops while you wear them, PlasmaPods requests it once more before closing the input ([#402](https://github.com/Lucenx9/PlasmaPods/pull/402)).
- With more than one pair, the name at the top of the panel is as large and bold as with a single pair. Long names keep the number that tells identical pairs apart ([#401](https://github.com/Lucenx9/PlasmaPods/pull/401)).
- Speaking while an app uses the AirPods as a headset no longer lowers the call volume, which could stay low in later calls. **During conversations** changes the volume of the stereo output only ([#398](https://github.com/Lucenx9/PlasmaPods/pull/398)).
- Speaking while an app records from the HD microphone no longer lowers the volume or pauses playback for **During conversations** ([#403](https://github.com/Lucenx9/PlasmaPods/pull/403)).
- A listening mode chosen just before **Refresh controls** or a brief loss of the AirPods controls is remembered once the AirPods confirm it ([#397](https://github.com/Lucenx9/PlasmaPods/pull/397)).
- In **Audio and playback**, hidden controls ignore keystrokes and releasing a press after a service restart no longer opens the microphone menu ([#386](https://github.com/Lucenx9/PlasmaPods/pull/386)).
- A successful change to another setting no longer suppresses a late save error ([#392](https://github.com/Lucenx9/PlasmaPods/pull/392)).
- Switching connected pairs no longer repeats battery alerts, reconnecting no longer announces the initial listening mode, and turning off the lid popup discards outstanding openings ([#392](https://github.com/Lucenx9/PlasmaPods/pull/392)).
- An unrelated volume or battery update no longer interrupts a serial number request on a service that reports session changes ([#392](https://github.com/Lucenx9/PlasmaPods/pull/392)).
- In **Device and diagnostics**, the hidden name field and serial number button no longer respond to keystrokes while the AirPods model is unknown ([#385](https://github.com/Lucenx9/PlasmaPods/pull/385)).
- **Listening profiles** waits for a mode reading before enabling Apply, clears the previous rule draft when a profile is recreated and keeps reporting blocked rules through control retries ([#387](https://github.com/Lucenx9/PlasmaPods/pull/387)).
- **Panel and notifications** shows shortcut instructions only for AirPods with listening modes. Pressing Space can no longer toggle the hidden mode notification switch ([#384](https://github.com/Lucenx9/PlasmaPods/pull/384)).
- A pending choice no longer appears as a default or a saved value while the widget is sending it ([#388](https://github.com/Lucenx9/PlasmaPods/pull/388)).
- A delayed report can no longer enable noise cancellation with one AirPod after you turned it back off ([#388](https://github.com/Lucenx9/PlasmaPods/pull/388)).
- After a call, the HD microphone stays available if the app briefly reopens the input without receiving audio. It retries once if the app keeps listening ([#380](https://github.com/Lucenx9/PlasmaPods/pull/380)).
- Battery history keeps the selected reading as samples roll over and updates the preview under a stationary pointer ([#389](https://github.com/Lucenx9/PlasmaPods/pull/389)).
- If deleting battery history fails, you can retry after restarting PlasmaPods without displaying the old readings ([#389](https://github.com/Lucenx9/PlasmaPods/pull/389)).
- You can retry a failed KWallet key removal after restarting PlasmaPods, and nearby readings for other pairs continue while the wallet waits ([#394](https://github.com/Lucenx9/PlasmaPods/pull/394)).
- **AirPods controls** offers **Refresh controls** when a change such as press speed, press and hold, swipe interval or tone volume stays unconfirmed. Before, only reconnecting the AirPods could confirm it ([#381](https://github.com/Lucenx9/PlasmaPods/pull/381)).
- Device details no longer shows serial numbers for another pair or brings back a completed rename after an external name change ([#390](https://github.com/Lucenx9/PlasmaPods/pull/390)).
- If an app switches the AirPods to the headset profile while Conversation Awareness has lowered the volume, the original volume returns when stereo does, even after a short call ([#395](https://github.com/Lucenx9/PlasmaPods/pull/395), [#396](https://github.com/Lucenx9/PlasmaPods/pull/396)).
- Inserting the second AirPod during a conversation no longer cancels playback resumption ([#393](https://github.com/Lucenx9/PlasmaPods/pull/393)).
- The output selector keeps the last known default when the audio server briefly fails to report it ([#393](https://github.com/Lucenx9/PlasmaPods/pull/393)).
- Holding the mouse button on a picker option while the widget switches pairs or the service restarts no longer changes a setting on release ([#382](https://github.com/Lucenx9/PlasmaPods/pull/382)).
- The Updates page recognizes queued checks, retries a missing status and follows automatic checks while open ([#391](https://github.com/Lucenx9/PlasmaPods/pull/391)).
- The panel shows **Settings unavailable** while the service cannot read its settings file and runs without your saved choices ([#399](https://github.com/Lucenx9/PlasmaPods/pull/399)).

## [0.1.0-beta.7] - 2026-12-23

### Changed

- Battery history shows all 48 readings on one interactive chart. Select a time to see the exact levels ([#368](https://github.com/Lucenx9/PlasmaPods/pull/368)).
- The main panel loads faster because the widget now loads four settings pages only when you open them ([#333](https://github.com/Lucenx9/PlasmaPods/pull/333)).
- When the AirPods are disconnected, the widget shows AirPods instead of over-ear headphones and gives **Connect** and **Forget pair…** equal prominence ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).
- **Show serial numbers** looks like a button, and switches fade between colors as they move ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).

### Fixed

- The Left, Right and Case headings in the battery history line up with their readings ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).
- Battery history resumes after a failed write, such as when the disk fills up. You can keep the existing history and leave the service running ([#366](https://github.com/Lucenx9/PlasmaPods/pull/366)).
- Battery history keeps recording after the computer’s clock is set back ([#312](https://github.com/Lucenx9/PlasmaPods/pull/312)).
- The battery history warning goes away after you clear the history or turn it off ([#313](https://github.com/Lucenx9/PlasmaPods/pull/313)).
- Auto Pause, resume, stem presses and pausing during conversations work with Google Chrome even when a separate process plays the audio ([#325](https://github.com/Lucenx9/PlasmaPods/pull/325)).
- If removing one AirPod pauses playback, putting it in the case resumes playback in the other ear ([#358](https://github.com/Lucenx9/PlasmaPods/pull/358)).
- A media player that stops responding no longer blocks Auto Pause and stem presses for the other players ([#326](https://github.com/Lucenx9/PlasmaPods/pull/326)).
- After a conversation, PlasmaPods retries volume restoration for about 20 seconds if the audio server briefly stops responding ([#375](https://github.com/Lucenx9/PlasmaPods/pull/375)).
- When an app releases the HD microphone, PlasmaPods briefly restarts playback to restore sound in both ears ([#355](https://github.com/Lucenx9/PlasmaPods/pull/355)).
- When PlasmaPods is busy, an app that opens the HD microphone immediately after another call no longer receives audio from the previous call ([#349](https://github.com/Lucenx9/PlasmaPods/pull/349)).
- A single failed audio output check no longer interrupts the HD microphone during calls or leaves volume controls unavailable. **Enable HD and keep stereo** retries a failed Bluetooth input check. A session-only HD microphone turns off even if stereo drops and quickly returns ([#347](https://github.com/Lucenx9/PlasmaPods/pull/347)).
- After **Enable HD and keep stereo**, PlasmaPods retries restoring automatic headset switching if the first attempt fails ([#348](https://github.com/Lucenx9/PlasmaPods/pull/348)).
- An HD microphone enabled for the current session returns if switching pairs or disconnecting fails ([#328](https://github.com/Lucenx9/PlasmaPods/pull/328)).
- PlasmaPods restores a remembered HD microphone if switching pairs or disconnecting fails ([#316](https://github.com/Lucenx9/PlasmaPods/pull/316)).
- Choosing an unconfirmed microphone side again sends it to the AirPods even when it is already saved ([#327](https://github.com/Lucenx9/PlasmaPods/pull/327)).
- Retrying a microphone side change preserves listening profiles applied since connecting and leaves the stem controls alone ([#361](https://github.com/Lucenx9/PlasmaPods/pull/361)).
- Auto-connect respects a manual disconnect even if confirmation takes too long ([#338](https://github.com/Lucenx9/PlasmaPods/pull/338)).
- After a long suspend, AirPods detected shortly before the computer went to sleep can trigger the nearby notification and auto-connect again ([#318](https://github.com/Lucenx9/PlasmaPods/pull/318)).
- Controls recover when the same AirPods reconnect through a different Bluetooth adapter between scans ([#330](https://github.com/Lucenx9/PlasmaPods/pull/330)).
- Refreshing or retrying the controls while the AirPods stay connected no longer repeats the connection notification ([#319](https://github.com/Lucenx9/PlasmaPods/pull/319)).
- Clicking **Connect** again while the AirPods are connecting no longer reports them as disconnected ([#320](https://github.com/Lucenx9/PlasmaPods/pull/320)).
- PlasmaPods retries a saved listening mode if the first attempt after reconnecting fails and the AirPods stay connected ([#350](https://github.com/Lucenx9/PlasmaPods/pull/350)).
- Pinned listening settings return on reconnect even if their listening mode is unavailable, for example with one AirPod in ([#335](https://github.com/Lucenx9/PlasmaPods/pull/335)).
- Changing another listening setting while a saved or pinned mode is unavailable, for example with one AirPod in, keeps that mode queued for restoration ([#342](https://github.com/Lucenx9/PlasmaPods/pull/342)).
- If the listening mode cycle excludes Off, changing **Allow Off Mode** no longer cancels a retry to restore the cycle ([#362](https://github.com/Lucenx9/PlasmaPods/pull/362)).
- An app rule waiting for its listening mode still applies after you edit another listening profile ([#334](https://github.com/Lucenx9/PlasmaPods/pull/334)).
- An app rule blocked while you wear only one AirPod applies when its listening mode becomes available, and the warning clears ([#314](https://github.com/Lucenx9/PlasmaPods/pull/314)).
- The listening profile warning stays while an app rule is still waiting for its listening mode ([#339](https://github.com/Lucenx9/PlasmaPods/pull/339)).
- The listening profile warning goes away when a blocked app rule is cancelled ([#329](https://github.com/Lucenx9/PlasmaPods/pull/329)).
- The “Could not save settings” warning goes away once pinning the listening settings saves the choice ([#340](https://github.com/Lucenx9/PlasmaPods/pull/340)).
- “Could not send command” stays visible only while a saved control that failed to send is waiting for a retry, even if Off becomes unavailable or the controls reconnect. The microphone side has a separate retry ([#374](https://github.com/Lucenx9/PlasmaPods/pull/374)).
- The “Could not send command” warning goes away once saved controls reach the AirPods on a retry ([#317](https://github.com/Lucenx9/PlasmaPods/pull/317)).
- Warnings stay visible until their own cause clears, even if you change listening modes or fix a different problem. The next warning then appears ([#353](https://github.com/Lucenx9/PlasmaPods/pull/353)).
- Holding **Space** on the panel icon or a button in the popup or settings activates it once, on release ([#360](https://github.com/Lucenx9/PlasmaPods/pull/360)).
- After a pair switch or service restart, a key held in a picker can no longer select another pair, change settings or open a menu ([#367](https://github.com/Lucenx9/PlasmaPods/pull/367)).
- A slider that regains focus no longer responds to an arrow key held from another control ([#363](https://github.com/Lucenx9/PlasmaPods/pull/363)).
- Holding an arrow key on a slider no longer fails with “Service busy” when the computer is slow to apply each step ([#343](https://github.com/Lucenx9/PlasmaPods/pull/343)).
- The Left and Right arrow keys move sliders the right way in right-to-left languages ([#337](https://github.com/Lucenx9/PlasmaPods/pull/337)).
- Scrolling over a picker or **Tone volume** with the mouse wheel leaves the pair and its settings unchanged and sends no commands ([#324](https://github.com/Lucenx9/PlasmaPods/pull/324)).
- If the service restarts while you hold **Disable proximity**, releasing the button leaves proximity unchanged ([#357](https://github.com/Lucenx9/PlasmaPods/pull/357)).
- If the service stops or restarts while you hold **Check for updates**, releasing the button no longer starts a check ([#359](https://github.com/Lucenx9/PlasmaPods/pull/359)).
- Screen readers announce which listening mode is active in the panel ([#344](https://github.com/Lucenx9/PlasmaPods/pull/344)).
- Screen readers announce the selected option in settings pickers and the selected pair in the pair picker ([#336](https://github.com/Lucenx9/PlasmaPods/pull/336)).
- Assistive tools can open settings pickers and choose an option ([#341](https://github.com/Lucenx9/PlasmaPods/pull/341)).
- Assistive tools can raise and lower the sliders one step at a time ([#345](https://github.com/Lucenx9/PlasmaPods/pull/345)).
- The PlasmaPods logo in **About and updates** is visible on dark themes ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).
- Plasma Shell no longer logs a binding loop for `optionsAvailable` when the widget loads with nearby AirPods turned on ([#365](https://github.com/Lucenx9/PlasmaPods/pull/365)).
- `plasmapods-cli disconnect` works while the AirPods’ controls are unavailable ([#315](https://github.com/Lucenx9/PlasmaPods/pull/315)).
- `plasmapods-cli volume +5` is rejected instead of setting the volume to 5% ([#321](https://github.com/Lucenx9/PlasmaPods/pull/321)).
- Rerunning the per-user installer replaces empty service, CLI or updater executables ([#332](https://github.com/Lucenx9/PlasmaPods/pull/332)).
- Rerunning the per-user installer restores a missing or empty widget entry point or keyboard shortcut file ([#331](https://github.com/Lucenx9/PlasmaPods/pull/331)).

## [0.1.0-beta.6] - 2026-12-21

### Added

- The tray tooltip shows the pair name, time and [last nearby battery levels](docs/battery-observations.md#tray-tooltip) while disconnected ([#273](https://github.com/Lucenx9/PlasmaPods/pull/273)).
- A notification after an update when PlasmaPods finds legacy preferences ([#221](https://github.com/Lucenx9/PlasmaPods/pull/221)).
- A retry for the HD microphone after a reconnect times out ([#215](https://github.com/Lucenx9/PlasmaPods/pull/215)).
- A link to the KDE Store listing in the README ([#192](https://github.com/Lucenx9/PlasmaPods/pull/192)).
- When several pairs are listed, the panel identifies the selected pair if it’s the default audio output ([#274](https://github.com/Lucenx9/PlasmaPods/pull/274)).

### Changed

- Pickers, the press-and-hold cycle, toggles, sliders and listening modes keep showing a choice until the AirPods confirm it ([#230](https://github.com/Lucenx9/PlasmaPods/pull/230)–[#237](https://github.com/Lucenx9/PlasmaPods/pull/237)).
- **Apply profile** replaces pending manual choices for settings the AirPods have reported, while app rules and reconnect presets keep them. The listening mode follows its own rules ([#238](https://github.com/Lucenx9/PlasmaPods/pull/238)).
- Saved controls are replayed once per Bluetooth connection ([#207](https://github.com/Lucenx9/PlasmaPods/pull/207)).
- The HD microphone is offered only on models whose firmware can record ([#218](https://github.com/Lucenx9/PlasmaPods/pull/218)).
- The AirPods Max 2 listening mode cycle is labelled as a widget default ([#201](https://github.com/Lucenx9/PlasmaPods/pull/201)).
- Toggle menus open below their toggle, and pairs with the same or long names are easier to tell apart ([#212](https://github.com/Lucenx9/PlasmaPods/pull/212), [#227](https://github.com/Lucenx9/PlasmaPods/pull/227)).
- Refreshed popup listening modes, pair title and playback icons ([#226](https://github.com/Lucenx9/PlasmaPods/pull/226)).

### Fixed

- A Bluetooth reconnect detected while switching pairs once again restores the returning pair’s settings and listening profiles ([#307](https://github.com/Lucenx9/PlasmaPods/pull/307)).
- A startup retry no longer undoes an app’s listening profile or a setting already sent before a later profile write failed ([#306](https://github.com/Lucenx9/PlasmaPods/pull/306)).
- Dragging back to an unconfirmed Adaptive Audio or tone volume value retries it without sending an intermediate value ([#305](https://github.com/Lucenx9/PlasmaPods/pull/305)).
- Retrying a failed restore no longer overwrites listening settings from a profile you just applied ([#304](https://github.com/Lucenx9/PlasmaPods/pull/304)).
- A late reply to Forget pair no longer reports success after a newer attempt fails or the session changes ([#303](https://github.com/Lucenx9/PlasmaPods/pull/303)).
- A failed HD microphone retry no longer checks Remember again while the widget waits for an accepted opt-out ([#302](https://github.com/Lucenx9/PlasmaPods/pull/302)).
- Restarting the service clears an unfinished pair selection so the picker can be used again immediately ([#301](https://github.com/Lucenx9/PlasmaPods/pull/301)).
- An invalid manual control value no longer stops PlasmaPods from loading settings for every pair ([#300](https://github.com/Lucenx9/PlasmaPods/pull/300)).
- The CLI shows usage for a malformed listening profile application ID even when the service is stopped ([#299](https://github.com/Lucenx9/PlasmaPods/pull/299)).
- Switching back to a pair that stayed connected no longer lets the same app’s listening profile undo your manual changes ([#298](https://github.com/Lucenx9/PlasmaPods/pull/298)).
- A battery report that lists the same component twice can no longer replace its last charge level or trigger a false low-battery alert ([#296](https://github.com/Lucenx9/PlasmaPods/pull/296)).
- The About and updates page clears a failed check from the previous service even when the new service cannot report its update status ([#295](https://github.com/Lucenx9/PlasmaPods/pull/295)).
- The About and updates page now refreshes the installed version and update method when the service restarts between status reports ([#294](https://github.com/Lucenx9/PlasmaPods/pull/294)).
- Releasing a settings button held across a service restart no longer triggers actions such as deleting a profile or clearing battery history ([#293](https://github.com/Lucenx9/PlasmaPods/pull/293)).
- An invalid listening mode in a saved profile no longer hides other preferences or prevents assigning its app to a valid profile ([#292](https://github.com/Lucenx9/PlasmaPods/pull/292)).
- Rerunning the installer restores missing per-user commands, service units and the update certificate without downgrading PlasmaPods ([#291](https://github.com/Lucenx9/PlasmaPods/pull/291)).
- Settings now show the selected pair’s number when several pairs share a name ([#290](https://github.com/Lucenx9/PlasmaPods/pull/290)).
- PlasmaPods marks battery history with percentages above 100% as unavailable and leaves the affected file intact ([#289](https://github.com/Lucenx9/PlasmaPods/pull/289)).
- D-Bus clients get a consistent, translatable message when PlasmaPods cannot start an update check ([#288](https://github.com/Lucenx9/PlasmaPods/pull/288)).
- The listening mode cycle ignores keyboard input on hidden options and cancels held presses when the session or selection changes ([#282](https://github.com/Lucenx9/PlasmaPods/pull/282)).
- The widget hides the charging icon and Optimized label when the battery level is missing, while keeping them available at 0% ([#284](https://github.com/Lucenx9/PlasmaPods/pull/284)).
- The volume percentage follows the slider while you drag it and while the widget waits for the audio output to update ([#287](https://github.com/Lucenx9/PlasmaPods/pull/287)).
- Automatic resume now skips players that disappear or become ambiguous while PlasmaPods checks the paused track ([#280](https://github.com/Lucenx9/PlasmaPods/pull/280)).
- If Bluetooth takes too long to disconnect, the widget explains the timeout in English or Italian ([#278](https://github.com/Lucenx9/PlasmaPods/pull/278)).
- A service restart no longer announces the first listening mode as a change when the same pair reconnects ([#277](https://github.com/Lucenx9/PlasmaPods/pull/277)).
- You can refresh an unconfirmed Noise Cancellation with One AirPod setting without disconnecting Bluetooth. PlasmaPods skips a redundant write when the initial reading matches ([#276](https://github.com/Lucenx9/PlasmaPods/pull/276)).
- **Enable HD and keep stereo** no longer crashes WirePlumber 0.5.21 or earlier. On those versions it leaves headset switching to the system ([#275](https://github.com/Lucenx9/PlasmaPods/pull/275)).
- Low battery alerts no longer repeat when the control channel retries on the same Bluetooth connection ([#279](https://github.com/Lucenx9/PlasmaPods/pull/279)).
- Battery runtime estimates now use fresh readings between minute samples and reset when the charge rises ([#265](https://github.com/Lucenx9/PlasmaPods/pull/265)).
- Uninstalling stops a manual update even if the daily timer file is missing ([#257](https://github.com/Lucenx9/PlasmaPods/pull/257)).
- The app rule editor keeps the latest assignment during a save and shows later changes from another client even after a quick reversal ([#256](https://github.com/Lucenx9/PlasmaPods/pull/256)).
- Invalid CLI commands show usage even when the PlasmaPods service is stopped ([#258](https://github.com/Lucenx9/PlasmaPods/pull/258)).
- Enabling nearby readings no longer brings back stale auto-connect or case popup settings saved while proximity was off ([#281](https://github.com/Lucenx9/PlasmaPods/pull/281)).
- Invalid values in a saved listening preset no longer block valid manual choices when the AirPods reconnect ([#285](https://github.com/Lucenx9/PlasmaPods/pull/285)).
- A service restart cancels held button presses and closes open toggle menus, microphone choices and the Forget pair confirmation ([#255](https://github.com/Lucenx9/PlasmaPods/pull/255)).
- After you quickly switch a setting off and back on, the widget shows later changes from another client immediately ([#254](https://github.com/Lucenx9/PlasmaPods/pull/254)).
- You can reselect and apply an unconfirmed press-and-hold cycle without first sending a different cycle ([#272](https://github.com/Lucenx9/PlasmaPods/pull/272)).
- **Swipe interval** recognizes zero as Standard and matches the Longer and Longest settings on AirPods Pro 2 ([#283](https://github.com/Lucenx9/PlasmaPods/pull/283)).
- The press-and-hold cycle keeps your unsubmitted choices when Off becomes available or unavailable, dropping only modes you can no longer select ([#268](https://github.com/Lucenx9/PlasmaPods/pull/268)).
- A control channel retry no longer reapplies saved settings over newer changes while another setting waits for a Reading ([#253](https://github.com/Lucenx9/PlasmaPods/pull/253)).
- The widget clears stale toggle, rename and app rule requests and command errors when the service restarts with the same pair ([#252](https://github.com/Lucenx9/PlasmaPods/pull/252)).
- Bluetooth power and device changes stay visible after BlueZ removes another interface from the adapter ([#259](https://github.com/Lucenx9/PlasmaPods/pull/259)).
- KDE Store setup now shows a startup error if the service fails to connect after installation or a start attempt ([#269](https://github.com/Lucenx9/PlasmaPods/pull/269)).
- A battery history failure or other temporary error no longer hides a warning about unsaved settings ([#251](https://github.com/Lucenx9/PlasmaPods/pull/251)).
- You can retry a microphone side that PlasmaPods could not save once the confirmation wait expires ([#247](https://github.com/Lucenx9/PlasmaPods/pull/247)).
- A setting the AirPods accepted but PlasmaPods could not save now shows a warning ([#239](https://github.com/Lucenx9/PlasmaPods/pull/239)).
- Listening profile rules survive blank or padded application IDs and delayed replies ([#193](https://github.com/Lucenx9/PlasmaPods/pull/193), [#196](https://github.com/Lucenx9/PlasmaPods/pull/196), [#200](https://github.com/Lucenx9/PlasmaPods/pull/200)).
- Forgetting another pair no longer turns automatic HD microphone access back on after an opt-out failed to save ([#267](https://github.com/Lucenx9/PlasmaPods/pull/267)).
- The HD microphone stays open across brief audio gaps, accepts larger packets and waits for FFmpeg before capture ([#195](https://github.com/Lucenx9/PlasmaPods/pull/195), [#210](https://github.com/Lucenx9/PlasmaPods/pull/210), [#216](https://github.com/Lucenx9/PlasmaPods/pull/216)).
- Stereo balance is kept during conversations and through Bluetooth readback, and AACP is retried on reconnect ([#198](https://github.com/Lucenx9/PlasmaPods/pull/198), [#199](https://github.com/Lucenx9/PlasmaPods/pull/199)).
- Lowering the volume from above 100% preserves the left and right channel balance ([#261](https://github.com/Lucenx9/PlasmaPods/pull/261)).
- A failed volume slider change during a conversation no longer leaves the volume lowered after speech ends ([#270](https://github.com/Lucenx9/PlasmaPods/pull/270)).
- A lowered conversation volume is restored after the link drops, the output vanishes or the mixer fails repeatedly ([#205](https://github.com/Lucenx9/PlasmaPods/pull/205), [#208](https://github.com/Lucenx9/PlasmaPods/pull/208), [#219](https://github.com/Lucenx9/PlasmaPods/pull/219)).
- Rerunning the installer restores a missing per-user updater, including for the KDE Store service ([#262](https://github.com/Lucenx9/PlasmaPods/pull/262)).
- Rerunning the installer restores a missing update service unit without downgrading PlasmaPods or replacing the KDE Store widget ([#286](https://github.com/Lucenx9/PlasmaPods/pull/286)).
- Volume, mute and output changes now report when the audio mixer cannot start, times out or returns unreadable output ([#266](https://github.com/Lucenx9/PlasmaPods/pull/266)).
- Volume and mute controls reset when the audio output disappears ([#206](https://github.com/Lucenx9/PlasmaPods/pull/206)).
- Reconnect presets stay in step with the Bluetooth link ([#202](https://github.com/Lucenx9/PlasmaPods/pull/202)).
- A manual listening mode is remembered when the AirPods confirm it after a failed replacement or a duplicate request ([#248](https://github.com/Lucenx9/PlasmaPods/pull/248)).
- An unconfirmed Adaptive level is marked, and a manual listening mode confirmed late is still saved ([#203](https://github.com/Lucenx9/PlasmaPods/pull/203), [#209](https://github.com/Lucenx9/PlasmaPods/pull/209)).
- Sliders no longer jump back on late reports and stay with the pair that received the press ([#204](https://github.com/Lucenx9/PlasmaPods/pull/204), [#217](https://github.com/Lucenx9/PlasmaPods/pull/217), [#228](https://github.com/Lucenx9/PlasmaPods/pull/228)).
- Pickers show repeated readings after a reversal or rapid changes ([#225](https://github.com/Lucenx9/PlasmaPods/pull/225), [#229](https://github.com/Lucenx9/PlasmaPods/pull/229)).
- Beta 5 widgets show the latest Allow Off reading once the choice settles, and the CLI shows pending modes from Beta 5 services ([#250](https://github.com/Lucenx9/PlasmaPods/pull/250)).
- Battery history consent is saved before readings are cleared, and the battery tooltip survives a service reset ([#222](https://github.com/Lucenx9/PlasmaPods/pull/222), [#224](https://github.com/Lucenx9/PlasmaPods/pull/224)).
- Turning off battery history while offline immediately hides old readings even if deleting them fails ([#263](https://github.com/Lucenx9/PlasmaPods/pull/263)).
- The Store widget starts the service when DNF needs setup and keeps the setup warning ([#213](https://github.com/Lucenx9/PlasmaPods/pull/213), [#223](https://github.com/Lucenx9/PlasmaPods/pull/223)).
- Turning battery sharing off and back on quickly now retries it after another provider leaves ([#271](https://github.com/Lucenx9/PlasmaPods/pull/271)).
- Screen readers can identify each pair in the picker, including pairs with the same name, and tell which are connected ([#260](https://github.com/Lucenx9/PlasmaPods/pull/260)).
- Assistive tools can open the pair picker and select a pair using the Press action ([#264](https://github.com/Lucenx9/PlasmaPods/pull/264)).
- The tray's Conversation Awareness action is labelled and confirms a chosen default ([#211](https://github.com/Lucenx9/PlasmaPods/pull/211)).

## [0.1.0-beta.5] - 2026-12-17

### Added

- Install the service from the widget on Linux x86-64 with Plasma 6.3 or later, and check your version under **About and updates**.
- Signed APT, DNF and Pacman repositories, offered by the installer.
- Forget local PlasmaPods data for a confirmed pair.
- Charging and optimized battery states in the Plasma tooltip.

### Changed

- Controls, microphone side and HD microphone mode are remembered per pair.
- Keyboard navigation reaches every settings picker.
- Manual listening choices are respected when apps change.

### Fixed

- Auto Pause no longer resumes a different track.
- The HD microphone stays available between calls and when apps open Bluetooth input first.
- Sliders and pickers keep the latest choice through late AirPods reports.

## [0.1.0-beta.4] - 2026-12-13

### Added

- The HD microphone (Experimental) in the standard microphone menu.
- Native music apps in listening profiles.

### Changed

- Off mode on AirPods Pro 2 and 3 requires confirmed permission.

### Fixed

- MPRIS players are matched and resumed reliably, including native apps and players that share an executable.
- Install and upgrade work on Atomic desktops and with noexec temporary mounts.
- Conversation volume is restored on shutdown.
- Panel activation is accessible.

## [0.1.0-beta.3] - 2026-12-13

### Added

- A one-command installer with daily updates that need no GitHub account.
- An experimental PipeWire microphone in the AirPods input menu.
- Auto Pause and resume, enabled on first use.

### Fixed

- Discovery resumes when BlueZ restarts.
- Settings pages are reachable by keyboard.
- Low-charge alerts follow the components in the latest report.

## [0.1.0-beta.2] - 2026-12-13

## [0.1.0-beta.1] - 2026-12-13

[Unreleased]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.10...HEAD
[0.1.0-beta.10]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.9...v0.1.0-beta.10
[0.1.0-beta.9]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.8...v0.1.0-beta.9
[0.1.0-beta.8]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.7...v0.1.0-beta.8
[0.1.0-beta.7]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.6...v0.1.0-beta.7
[0.1.0-beta.6]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.5...v0.1.0-beta.6
[0.1.0-beta.5]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.4...v0.1.0-beta.5
[0.1.0-beta.4]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.3...v0.1.0-beta.4
[0.1.0-beta.3]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.2...v0.1.0-beta.3
[0.1.0-beta.2]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.1...v0.1.0-beta.2
[0.1.0-beta.1]: https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1
