# Changelog

All notable changes to PlasmaPods are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Battery history shows all 48 readings on one interactive chart. Select a time to see the exact levels ([#368](https://github.com/Lucenx9/PlasmaPods/pull/368)).
- The widget prepares the main panel faster by loading four settings pages on demand ([#333](https://github.com/Lucenx9/PlasmaPods/pull/333)).
- While the AirPods are disconnected, the widget shows AirPods instead of over-ear headphones, and **Connect** is as prominent as **Forget pair…** ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).
- **Show serial numbers** looks like a button, and switches fade between colors as they move ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).

### Fixed

- The “Could not send command” warning stays while a saved setting that failed to send is still waiting, even if the AirPods stop allowing Off or their controls reconnect. This does not cover the saved microphone side. A setting that has not failed no longer keeps it on screen ([#374](https://github.com/Lucenx9/PlasmaPods/pull/374)).
- The volume no longer stays lowered after a conversation if the audio server stops responding for a few seconds. PlasmaPods keeps trying to restore it for about 20 seconds ([#375](https://github.com/Lucenx9/PlasmaPods/pull/375)).
- Battery history records again after a write fails, for example because the disk was full, without restarting the service or clearing the history ([#366](https://github.com/Lucenx9/PlasmaPods/pull/366)).
- Plasma Shell no longer logs a binding loop for `optionsAvailable` when the widget loads with nearby AirPods turned on ([#365](https://github.com/Lucenx9/PlasmaPods/pull/365)).
- Retrying a failed microphone side no longer undoes a listening profile applied since connecting or resets stem controls ([#361](https://github.com/Lucenx9/PlasmaPods/pull/361)).
- Releasing **Disable proximity** after the service restarted while it was held no longer sends the command ([#357](https://github.com/Lucenx9/PlasmaPods/pull/357)).
- Releasing **Check for updates** after the service stopped or restarted while it was held no longer sends the check ([#359](https://github.com/Lucenx9/PlasmaPods/pull/359)).
- Holding **Space** on the panel icon, or on a button in the popup or its settings, activates it once, when you release the key, instead of again and again ([#360](https://github.com/Lucenx9/PlasmaPods/pull/360)).
- PlasmaPods restarts AirPods playback after an app stops using the HD microphone, so that music and videos do not stay in only one ear. Expect a short gap in the sound ([#355](https://github.com/Lucenx9/PlasmaPods/pull/355)).
- Holding a key in a picker no longer selects another pair, changes its settings or opens a menu after a pair switch or service restart ([#367](https://github.com/Lucenx9/PlasmaPods/pull/367)).
- A slider that regains focus no longer responds to an arrow key held from another control ([#363](https://github.com/Lucenx9/PlasmaPods/pull/363)).
- Playback paused by taking one AirPod out resumes in the other when you put that AirPod in its case ([#358](https://github.com/Lucenx9/PlasmaPods/pull/358)).
- A warning no longer disappears because a different problem was solved or the listening mode changed. When several apply, the next one shows as soon as the first is resolved ([#353](https://github.com/Lucenx9/PlasmaPods/pull/353)).
- If restoring a listening mode cycle fails, changing **Allow Off Mode** no longer cancels the retry when the cycle excludes Off ([#362](https://github.com/Lucenx9/PlasmaPods/pull/362)).
- A saved listening mode returns after reconnecting even if the first attempt to send it fails while the AirPods stay connected ([#350](https://github.com/Lucenx9/PlasmaPods/pull/350)).
- One failed read of the audio output no longer stops the HD microphone during a call or leaves the volume controls unavailable, and **Enable HD and keep stereo** retries a failed read of the Bluetooth input. An HD microphone enabled only for this session now also ends when stereo drops and returns quickly ([#347](https://github.com/Lucenx9/PlasmaPods/pull/347)).
- Holding an arrow key on a slider no longer fails with “Service busy” when the computer is slow to apply each step ([#343](https://github.com/Lucenx9/PlasmaPods/pull/343)).
- Automatic headset switching comes back after an HD microphone session with **Enable HD and keep stereo** even if one attempt to restore it fails ([#348](https://github.com/Lucenx9/PlasmaPods/pull/348)).
- The Left and Right arrow keys move sliders the right way in right-to-left languages ([#337](https://github.com/Lucenx9/PlasmaPods/pull/337)).
- An app that opens the HD microphone right after another call no longer hears a moment of that call when PlasmaPods is busy ([#349](https://github.com/Lucenx9/PlasmaPods/pull/349)).
- Screen readers can announce the selected option in settings pickers and the selected pair in the pair picker ([#336](https://github.com/Lucenx9/PlasmaPods/pull/336)).
- Pinned listening settings return on reconnect even if their listening mode is unavailable, for example with one AirPod in ([#335](https://github.com/Lucenx9/PlasmaPods/pull/335)).
- Auto-connect no longer brings back AirPods you disconnected if the disconnection took too long to confirm ([#338](https://github.com/Lucenx9/PlasmaPods/pull/338)).
- An app rule waiting for its listening mode still applies after you edit another listening profile ([#334](https://github.com/Lucenx9/PlasmaPods/pull/334)).
- Rerunning the per-user installer replaces empty service, CLI or updater executables ([#332](https://github.com/Lucenx9/PlasmaPods/pull/332)).
- Rerunning the per-user installer restores a missing or empty widget entry point or keyboard shortcut file ([#331](https://github.com/Lucenx9/PlasmaPods/pull/331)).
- The listening profile warning stays while an app rule is still waiting for its listening mode ([#339](https://github.com/Lucenx9/PlasmaPods/pull/339)).
- Controls recover when the same AirPods reconnect through a different Bluetooth adapter between scans ([#330](https://github.com/Lucenx9/PlasmaPods/pull/330)).
- The listening profile warning goes away when a blocked app rule is cancelled ([#329](https://github.com/Lucenx9/PlasmaPods/pull/329)).
- An HD microphone enabled for the current session returns if switching pairs or disconnecting fails ([#328](https://github.com/Lucenx9/PlasmaPods/pull/328)).
- The “Could not save settings” warning goes away once pinning the listening settings saves the choice ([#340](https://github.com/Lucenx9/PlasmaPods/pull/340)).
- Auto Pause, resume, stem presses and pausing during conversations now work with Google Chrome, which plays audio from a separate process ([#325](https://github.com/Lucenx9/PlasmaPods/pull/325)).
- Assistive tools can open settings pickers and choose an option ([#341](https://github.com/Lucenx9/PlasmaPods/pull/341)).
- The PlasmaPods logo in **About and updates** is visible on dark themes ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).
- Assistive tools can raise and lower the sliders one step at a time ([#345](https://github.com/Lucenx9/PlasmaPods/pull/345)).
- The Left, Right and Case headings in the battery history line up with their readings ([#323](https://github.com/Lucenx9/PlasmaPods/pull/323)).
- The “Could not send command” warning goes away once saved controls reach the AirPods on a retry ([#317](https://github.com/Lucenx9/PlasmaPods/pull/317)).
- The connection notification no longer repeats when PlasmaPods refreshes or retries the controls of AirPods that stayed connected ([#319](https://github.com/Lucenx9/PlasmaPods/pull/319)).
- Changing another listening setting while a saved or pinned listening mode waits, for example with one AirPod in, no longer stops that mode from returning ([#342](https://github.com/Lucenx9/PlasmaPods/pull/342)).
- A media player that stops responding no longer blocks Auto Pause and stem presses for the other players ([#326](https://github.com/Lucenx9/PlasmaPods/pull/326)).
- Battery history keeps recording after the computer’s clock is set back ([#312](https://github.com/Lucenx9/PlasmaPods/pull/312)).
- After a long suspend, AirPods seen shortly before it trigger the nearby notice and auto-connect again ([#318](https://github.com/Lucenx9/PlasmaPods/pull/318)).
- The battery history warning goes away after you clear the history or turn it off ([#313](https://github.com/Lucenx9/PlasmaPods/pull/313)).
- A remembered HD microphone comes back after switching pairs or disconnecting fails ([#316](https://github.com/Lucenx9/PlasmaPods/pull/316)).
- An app rule blocked while only one AirPod is worn now applies once its listening mode is available, and its warning goes away ([#314](https://github.com/Lucenx9/PlasmaPods/pull/314)).
- `plasmapods-cli volume +5` is rejected instead of setting the volume to 5% ([#321](https://github.com/Lucenx9/PlasmaPods/pull/321)).
- Choosing an unconfirmed microphone side again sends it to the AirPods even when it is already saved ([#327](https://github.com/Lucenx9/PlasmaPods/pull/327)).
- `plasmapods-cli disconnect` works while the AirPods’ controls are unavailable ([#315](https://github.com/Lucenx9/PlasmaPods/pull/315)).
- Clicking **Connect** again while the AirPods are connecting no longer reports them as disconnected ([#320](https://github.com/Lucenx9/PlasmaPods/pull/320)).
- Scrolling with the mouse wheel over a picker or **Tone volume** no longer changes or sends AirPods settings or switches pairs ([#324](https://github.com/Lucenx9/PlasmaPods/pull/324)).
- Screen readers announce which listening mode is active in the panel ([#344](https://github.com/Lucenx9/PlasmaPods/pull/344)).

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

[Unreleased]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.6...HEAD
[0.1.0-beta.6]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.5...v0.1.0-beta.6
[0.1.0-beta.5]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.4...v0.1.0-beta.5
[0.1.0-beta.4]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.3...v0.1.0-beta.4
[0.1.0-beta.3]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.2...v0.1.0-beta.3
[0.1.0-beta.2]: https://github.com/Lucenx9/PlasmaPods/compare/v0.1.0-beta.1...v0.1.0-beta.2
[0.1.0-beta.1]: https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1
