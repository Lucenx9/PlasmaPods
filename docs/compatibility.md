# AirPods compatibility

All profiles are **experimental**. The checks use synthetic packets, including examples based on the [LibrePods metadata format](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/AAP%20Definitions.md#metadata). No model has passed the full hardware checklist yet. The controls below describe what PlasmaPods offers when it recognizes a model. Available settings can vary with firmware.

| Profile | Model numbers for `./scripts/demo` | Listening controls | Test status |
|---|---|---|---|
| AirPods 1 | A1523 A1722 | None | Simulated |
| AirPods 2 | A2032 A2031 | None | Simulated |
| AirPods 3 | A2565 A2564 | None | Simulated |
| AirPods 4 | A3053 A3050 A3054 | None | Simulated |
| AirPods 4 ANC | A3056 A3055 A3057 | Adaptive | Simulated |
| AirPods 5 | A3531 A3532 A3533 | Adaptive | Simulated |
| AirPods 5 with Wireless Charging Case | A3439 A3440 A3441 | Adaptive | Simulated |
| AirPods Pro 1 | A2084 A2083 | ANC and Transparency | Simulated |
| AirPods Pro 2 | A2931 A2699 A2698 A2618 A2619 A3047 A3048 A3049 | Adaptive | Simulated and [one-AirPod controls on A3047](#noise-cancellation-with-one-airpod) |
| AirPods Pro 3 | A3063 A3064 A3065 | Adaptive | Simulated and [HD dictation](#hd-microphone-evidence) |
| AirPods Max 1 | A2096 A3184 | ANC and Transparency | Simulated |
| AirPods Max 2 | A3454 | Adaptive | Simulated |

The numbers follow [Apple’s identification guide](https://support.apple.com/en-us/109525) with two exceptions. A [Pods user](https://github.com/superultrainc/pods/issues/116) saw A2618 in the AACP metadata of AirPods Pro 2 with a Lightning case. The earbuds were marked A2698 and A2699. Following [Pods v1.0.6](https://github.com/superultrainc/pods/releases/tag/v1.0.6), PlasmaPods recognizes both A2618 and A2619 as AirPods Pro 2 and keeps the reported number. We tested both numbers with synthetic packets only.

PlasmaPods requests at least Medium L2CAP security before opening the AACP channel for every model. The model number arrives over that channel. [LibrePods #617](https://github.com/librepods-org/librepods/pull/617) reports that an A2096 started sending battery and model information after this change. Our test checks the local socket before connecting. Hardware behavior remains unverified here. If the kernel rejects the security request, the control session fails without changing the audio profile.

If BlueZ still reports the device as connected while controls are unavailable, PlasmaPods retries AACP after 1.5, 3 and 6 seconds, then every 30 seconds. **Retry** or a new [BlueZ service discovery notification](https://docs.rs/bluer/0.17.4/bluer/enum.DeviceProperty.html#variant.ServicesResolved) for that pair can end the wait early. The first attempt starts without waiting for discovery, since [AirPods can reconnect on their own](https://github.com/Explor3Universe/LinuxPods/releases/tag/v1.0.4). Retry timing and discovery notifications have only been tested with simulated devices.

A battery status of 5 preserves the reported charge and marks optimized charging. Only AirPods Pro 3 expose the charge limit control and only after a valid report for 0x3B. Pro 2 can display the optimized state. See [Apple’s charging guide](https://support.apple.com/en-us/119912) and [protocol references](../NOTICE). This distinction has synthetic coverage only.

Adaptive includes ANC, Transparency, Adaptive Audio and Conversation Awareness. Max uses a single battery gauge. An unknown device retains available readings and host audio controls. Device settings stay hidden until the service receives a recognized model number. The Bluetooth name never selects a profile. Support requires BlueZ to advertise AACP and the headphones to answer the handshake.

Personalized Volume is not offered. AirPods accept the setting (`0x26`), but [podsd](https://github.com/madeitdisfar/podsd) at bbe1436 reports that they then send `0x4C` messages and leave the volume change to the host. No project we checked decodes them, including the [AACP dissector](https://github.com/pabloaul/apple-wireshark) at 2e98222. The AirPods keep whatever an Apple device set. PlasmaPods ignores values saved by Beta 9 and older.

PlasmaPods does not tell the AirPods that it handles Personalized Volume, called Adaptive Volume in protocol notes. LibrePods users reported AirPods Pro 2 [stuck at full volume](https://github.com/librepods-org/librepods/issues/27) while it did, and [clearing those two bits](https://github.com/librepods-org/librepods/pull/192) fixed it there. The bits for Conversation Awareness and Adaptive stay set. This has synthetic coverage only.

The model list and Adaptive features follow Apple’s [model guide](https://support.apple.com/en-us/109525) and [listening feature guide](https://support.apple.com/en-us/104979). The exact Max controls, microphone selection and press duration on AirPods 3–5 are inferred. Older firmware may ignore commands. D-Bus rejects unavailable modes even if the last reported mode matches the request.

### Choosing a pair and an audio output

Choosing a pair in PlasmaPods selects its controls. To make that pair the system’s default audio output, click **Set as default** above the volume slider. **Switching output…** appears while PlasmaPods waits for the service. A check mark and **Default** show the last confirmed system default, even with one pair connected or the volume muted. An app can still play through a different output.

If an older service omits the default output status, use **Audio and playback → Use as default audio output**. If the pair has no audio output, **Output unavailable** replaces the volume controls until the output returns.

| Set the default | Confirmed by the system |
|---|---|
| ![Set as default above the volume slider](images/output-after-en.png) | ![Default audio output in English](images/default-output-en.png) |
| ![Rendi predefinita above the volume slider](images/output-after-it.png) | ![Default audio output in Italian](images/default-output-it.png) |

### Connected with no audio output

If the selected AirPods are connected and you are wearing at least one, PlasmaPods can ask [BlueZ 5.88](https://github.com/bluez/bluez/blob/5.88/doc/org.bluez.Device.rst#L25-L53) to connect missing profiles. The audio server must have reported the pair’s card missing for at least eight seconds. Putting an AirPod in later can also trigger the check. A card with its profile set to **Off** counts as present. PlasmaPods leaves the profile and default output choices to the system.

An unreadable card list restarts the wait. PlasmaPods checks again on an audio event or after eight seconds. It makes one Bluetooth request per connection, even if BlueZ refuses or times out. **Disconnect** cancels a pending check. Reopening the controls does not grant another attempt. **Output unavailable** clears when the audio output returns.

The timing follows [Pods 1.0.12](https://github.com/superultrainc/pods/blob/05439c2a0493b8d24775ae30a600dd4965772fd8/crates/core/src/policy/audio.rs#L150-L193). The tests simulate [PulseAudio 17 card lists](https://github.com/pulseaudio/pulseaudio/blob/v17.0/src/utils/pactl.c#L1158-L1222) and [PipeWire 1.4.2 Bluetooth addresses](https://github.com/PipeWire/pipewire/blob/1.4.2/spa/plugins/bluez5/bluez5-dbus.c#L1725-L1742). A successful BlueZ request does not guarantee an output. Recovery on hardware remains unverified.

### Auto Pause

With **Auto Pause** on, removing an AirPod pauses one local player using the selected AirPods output. The first wear report after connecting establishes a baseline. To keep listening with one AirPod, choose **Audio and playback → Pause only when the last AirPod is removed**.

**Resume when worn again** waits for the previous number of AirPods to be back in ear within 30 seconds. Putting one AirPod in the case within that time also resumes playback in the one still in ear. If the AirPods report the move from ear to case in one step, playback continues without a pause. If neither is in ear, playback stays paused. If the control channel closes and reopens on the same Bluetooth connection, the first wear report can still resume playback within those 30 seconds. PlasmaPods checks that the same player confirmed the pause and the same stream is still on that output. Speaking while playback is paused leaves this resume in place, so putting the AirPod back resumes playback even during the conversation. Taking an AirPod out after speech has paused playback also hands the pause over to this resume, within 30 seconds of the pause, if **Resume when the conversation ends** is on too. Changing tracks while paused cancels resume when the player reports a different [MPRIS track ID](https://specifications.freedesktop.org/mpris/latest/Player_Interface.html#Property:Metadata). Players that omit or reuse IDs can hide track changes. If a player closes its stream or fails to answer the metadata request, resume playback manually.

If a notification blocks playback when you put an AirPod in its case, PlasmaPods can try again when you put it back in your ear. If the resume check fails or times out, for example because the AirPods output is unavailable, resume playback manually.

Chromium plays audio from a child of the process that controls playback. PlasmaPods matches that child by its parent and process name. This was checked with Google Chrome 158.0.8127.36 on a private PipeWire 1.4.2 server and D-Bus session, with synthetic wear and speech events. Chrome can keep its stream open for about ten seconds after pausing, so playback paused by a shorter conversation stays paused.

[Apple enables Automatic Ear Detection by default](https://support.apple.com/en-us/108764). On a fresh setup, the [widget defaults](../src/preferences.rs) enable Auto Pause and Resume and leave the last-removal option off. Apple documents that removing both AirPods stops automatic resume. PlasmaPods can resume when both are back. Apple does not describe putting one in the case, so that resume is a PlasmaPods choice from [a report on AirPods Pro 2](https://github.com/Lucenx9/PlasmaPods/issues/346). Its coverage uses synthetic wear reports. Turning Auto Pause off preserves the saved resume choice for that pair.

### Adaptive Audio

Under **Noise control**, choose **Adaptive**. Move the slider left for **More noise** to hear more of your surroundings, or right for **Less noise** to reduce background sound. This follows the icons in [Apple’s macOS 27 example](https://cdsassets.apple.com/live/7WUAS350/images/airpods/macos-27-golden-gate-menu-bar-airpods-listening-mode-adaptive-slider.png). The AirPods stay in Adaptive mode and your media volume stays the same.

The slider now shows your saved level in the new direction. For example, a level of 25 moves from three quarters of the way across to one quarter. Without a report or saved choice, the [widget default](../plasmoid/contents/ui/Bridge.qml) is 50, consistent with [podsd’s reported default](https://github.com/madeitdisfar/podsd/blob/bbe14364d822ee06262ba4e7fb959ca9553482b4/README.md#L238-L256). Displaying that default sends no command.

![Adaptive Audio in the demo with More noise on the left and Less noise on the right](images/adaptive-after-en.png)

### Conversation Awareness

Turn on **Conversation Awareness** in the main panel. To change what happens to your media, open **Audio and playback** and choose under **During conversations**. **Volume cap** limits the output to that level. **Relative volume** uses a percentage of the starting volume. Once speech continues, both settle at three fifths of the percentage you choose. **Pause playback** has a separate option, **Resume when the conversation ends**. It resumes when the AirPods report the end, up to five minutes after their last speech report. If the control channel closes during speech, PlasmaPods may never receive the end of the conversation. Once the channel reopens on the same Bluetooth connection, the first report of an AirPod in ear resumes playback within 30 seconds of the pause. With a service that still uses the 30-second limit for every conversation, the widget shows **Resume if speech ends within 30 s**. If you took an AirPod out meanwhile, Auto Pause handles it as usual and playback waits until it is back in. If Auto Pause is off or ignores the removal of one AirPod, that option still applies while the other stays in ear. While an app uses the AirPods as a headset, PlasmaPods never starts lowering the volume, because [Apple describes this feature](https://support.apple.com/en-us/104979) as lowering media. While an app records from the [HD microphone](microphone.md), it never starts lowering the volume or pausing playback. [LibrePods](https://github.com/librepods-org/librepods/blob/d12d4111eca85e69c6993d3fc015991f0eefec8b/linux-rust/src/audio/hires_mic.rs#L368-L376) can turn Conversation Awareness off on the AirPods while its microphone captures. PlasmaPods leaves that setting alone. Whether AirPods report speech during a call is unverified.

On stereo outputs, the displayed volume and the cap use the louder channel. Both channels scale together to preserve the balance. For example, a 25% cap takes 50% and 25% to 25% and 12.5%. If the mixer omits the channel order, PlasmaPods leaves unequal levels alone. Tests use a virtual PulseAudio 17 output. With Bluetooth hardware volume, [PipeWire](https://gitlab.freedesktop.org/pipewire/pipewire/-/blob/master/spa/plugins/bluez5/bluez5-device.c) sends the louder channel as one level and scales both channels by the reported value. PlasmaPods accepts that rounding when the quieter channel stays within one unit of the same ratio. Hardware behavior remains unverified.

If a profile turns detection off during speech, PlasmaPods cancels automatic resume and restores the original volume only if it still controls the same output at the expected level. After a reconnect, the next conversation session waits for the previous one to finish restoring the volume. If the link drops while the volume is lowered, the output disappears before PlasmaPods can restore it. The next connection of the same pair restores the original level when the output returns within 20 seconds, but only if the output still has the level PlasmaPods set. If an app has switched the AirPods to the headset profile, PlasmaPods waits until stereo returns, with no time limit and under the same conditions. A manual volume change visible when PlasmaPods checks the mixer takes priority. An external mixer edit between the separate [pactl read and write](https://freedesktop.org/software/pulseaudio/doxygen/introspect_8h.html) can still be overwritten. After a mixer error, PlasmaPods tries again at once and then half a second after each failure, for about 20 seconds, under the same conditions. New speech during that time lowers the volume again and keeps the original level to restore. If the output is missing when speech starts, PlasmaPods lowers the volume when that output returns, including after a control-channel reconnect or a headset profile in between, unless you change the stereo volume, an app starts recording from the HD microphone, or the AirPods already reported the end of speech. Continued speech before the model is identified still updates that pending reduction. The five-minute wait still starts from the last speech report. If the control connection closes first, PlasmaPods tries at most twice more and continues once a new connection of the same pair stays open. If a volume write took effect but timed out, recovery can stop at an intermediate level because that change could also be manual.

Apple keeps media low [as long as the conversation continues](https://support.apple.com/guide/airpods/adjust-listening-mode-settings-dev6d977ff21/web). AirPods send no reports while speech goes on. [CAPod](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/main/java/eu/darken/capod/reaction/core/conversation/ConversationReaction.kt#L48-L52) recorded gaps of 21 to 32 seconds and reports no limit while the AirPods hear noise nearby. We have not repeated this on hardware. PlasmaPods therefore keeps the volume low until they report the end. It restores the volume five minutes after the last report, like CAPod, in case that report never arrives. Unlike Apple, PlasmaPods does not tell podcasts from music. Choose **Pause playback** to pause both.

On a fresh setup, the [widget default](../src/preferences.rs) is **Relative volume** at 60%, which settles at 36% of the starting volume. Apple lowers media [when you start speaking](https://support.apple.com/guide/airpods/adjust-listening-mode-settings-dev6d977ff21/web) but publishes no amount. Other Linux and Android tools that use a share of the volume hold [20% to 43%](../.scratch/conversation-awareness/research.md#1-default-volume). How loud this sounds on AirPods is unverified. A missing settings file counts as a fresh setup, so this includes an installation where you never changed a setting. Existing settings keep the volume unchanged unless you chose otherwise, because the file cannot tell a deliberate **Unchanged** from no choice. An older service reads a saved 60% default as a volume cap.

If you switch On and immediately back to Off, an On report can belong to the first command. PlasmaPods keeps showing Off until the next report.

[Apple’s guide](https://support.apple.com/en-us/104979) describes the feature without specifying a macOS default. With no report or saved choice, the switch shows off, the widget default from [Bridge.qml](../plasmoid/contents/ui/Bridge.qml). That hint sends no command. The [setting and speech packets](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/AAP%20Definitions.md#conversational-awareness) have synthetic coverage. The exact speech stages remain unverified on hardware.

### Off listening mode

On AirPods Pro 2 and Pro 3, open **Audio and playback** and enable **Allow Off Mode**. Then choose **Off** under **Noise Control**. [Apple’s macOS 27 guide](https://support.apple.com/guide/airpods/dev9812f5cc3/web) explains that selecting Off disables Hearing Protection where available. To leave Off, select another listening mode.

Without a report or saved choice, the [widget default](../plasmoid/contents/ui/Bridge.qml) shows the switch off, following Apple’s opt-in rule. This sends no command. A saved choice applies only to its pair.

The switch takes effect as soon as the command is sent, for direct selection, profiles and the stem cycle. A report from the AirPods that contradicts it turns the switch and Off back. The AirPods confirm every listening mode change, so if they refuse Off the panel shows an error. If the control channel reopens on the same Bluetooth connection, a permission already sent stays in effect without another write.

The [0x34 permission and 0x0D mode](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/control_commands.md) have synthetic coverage. [podsd reports](https://github.com/madeitdisfar/podsd/blob/9a33ce47cd304a19cfc049ed5582acd06ed4d070/src/settings.rs#L16-L21) that some AirPods Pro 3 never report the permission, and it [offers Off once the permission is set](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/README.md#L170). PlasmaPods follows the same rule. Hardware behavior remains unverified here.

### Noise cancellation with one AirPod

[Apple documents this option](https://support.apple.com/guide/airpods/adjust-listening-mode-settings-dev6d977ff21/web) for AirPods 4 (ANC), AirPods 5 and AirPods Pro. Turn on **Noise Cancellation with One AirPod** in **Audio and playback**. The switch leaves the current listening mode unchanged. With one AirPod in your ear, select **ANC** under **Noise Control**.

![Audio and playback in the demo with Noise Cancellation with One AirPod enabled](images/off-mode.png)

The switch takes effect as soon as the command is sent. A report from the AirPods that contradicts it turns the switch back. Without a report or a choice, it defaults to off in the widget, matching the [demo](../src/session.rs). Apple’s guide does not specify a macOS default.

On AirPods Pro 2 (A3047, BlueZ 5.88, 2026-12-20), requesting notifications after enabling the switch produced a wear Reading and no [0x1B Reading](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/control_commands.md#L111-L113) in 22 seconds. Repeating the [opening exchange](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/bluetooth/aacp.rs#L471-L481) on the same channel also failed to elicit a Reading. On reconnect the AirPods reported the enabled setting 319 ms before the service restored it. PlasmaPods now gives that initial Reading up to 350 ms after model identification and skips a matching write.

On the same pair with the HD microphone disabled, a tester invoked the `refreshOne` command, which opens a fresh AACP session, over D-Bus once the wait for a reading had expired after each change. The Bluetooth monitor saw the matching 0x1B Reading 146 ms after the refresh request when disabling the setting and 105 ms after the request when enabling it. Both sessions returned to **ready** in about 1.1 seconds with no Pending edit for the switch. PlasmaPods sent no further 0x1B write, and BlueZ stayed connected.

Removing one AirPod switched Adaptive to Transparency even with the setting enabled. After manual selection, the AirPods reported ANC for over 12 seconds with one AirPod worn. The listener could not confirm the acoustic effect.

## HD microphone evidence

The [HD input](microphone.md) is experimental. New [supported pairs](microphone.md#compatibility-and-transport) offer it automatically with stereo A2DP. Model recognition cannot establish that the firmware will send microphone audio.

| Evidence | What it covers |
|---|---|
| AirPods 2 A2031, firmware 6F21, Fedora 45, Discord | The [initial test](https://github.com/Lucenx9/PlasmaPods/issues/214#issuecomment-7844458703) and [three retries](https://github.com/Lucenx9/PlasmaPods/issues/214#issuecomment-7847807300) timed out without 0x58 audio, even with automatic headset switching disabled on one retry. The [4ac75b7 retest](https://github.com/Lucenx9/PlasmaPods/pull/216) confirmed a receive MTU of 2582 bytes. A2DP went from suspended to running. The counters identified one `0x0e/0x02` report, consistent with media playback. HD capture still timed out. AirPods 2 offer only a [manual trial](microphone.md#try-hd-on-older-airpods). Dictation remains unverified. |
| AirPods Pro 2 A3047, Fedora 45, Discord | One manual session with AAC stereo playback and HD capture after pausing automatic headset switching. Reuse across calls remains unverified. |
| AirPods Pro 2 A3048, Arch/Omarchy | [LibrePods #926](https://github.com/librepods-org/librepods/pull/926) reports a similar approach with PipeWire 1.6.9 and WirePlumber 0.5.18. This is independent evidence from another implementation. |
| AirPods Pro 3, Fedora, Superwhisper 1.5.1, December 2026 | With HD as the default input, PlasmaPods received Opus audio in [two short dictation tests](microphone.md#evidence-and-limits). The tests did not cover reconnecting or listening for the first words. |
| AirPods 4, Pro 2, Pro 3 and Max 2 | Simulated widget choices with and without a side selector. No audio is exercised by these checks. |
| Fedora 43, 44 and 45 packages on one host | Isolated WirePlumber policy checks passed with a synthetic source list. The WirePlumber and PipeWire versions were 0.5.11 with 1.4.8, 0.5.13 with 1.6.2 and 0.5.19 with 1.6.12. These checks cover applying and restoring the temporary setting without Bluetooth hardware. |
| WirePlumber 0.5.13, as in Ubuntu 26.04 | It publishes a [loopback output](https://github.com/PipeWire/wireplumber/blob/0.5.13/src/scripts/monitors/bluez.lua#L482-L522) and hides the one with the profile and codec, so PlasmaPods reads the profile from the card. Checked with simulated `pactl` output that matches a `pipewire-module-loopback` in a private PipeWire 1.4.2 session, not with AirPods. 0.5.14 removed the loopback. |

To report hardware results, include the model number, firmware, distribution, PipeWire and WirePlumber versions and app. Report separately whether stereo stayed available, the capture indicator cleared after hanging up, and the same input worked for a second call and after reconnecting with the option enabled. Omit recordings, addresses and serial numbers.

## Hardware controls

AirPods 1 and 2 have no stem settings. Profiles for AirPods 3 and newer, Pro and Max include tone volume, press speed and call controls. The listening mode cycle requires noise control. Volume swipe is enabled for Pro 2, Pro 3 and the wireless charging case variant of AirPods 5. Max uses a crown direction setting.

In **AirPods controls**, the widget shows your choice immediately. A new report replaces the requested value, including when the AirPods report their previous setting. Choosing the value the AirPods already reported saves it for the pair and sends nothing. The charge limit requires a reading from the current session. A saved preference alone cannot make that switch appear.

Most AirPods settings are reported when a control session opens, and [podsd at e4325ab](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/README.md#L239-L241) sees no confirmation after a change on AirPods Pro 3. [EarPort at 4c69a42](https://github.com/Anoryth/earport/commit/4c69a426d9a454ee0d8cded3ba72985e64ca4177) reports the same for press speed, press and hold and swipe interval on AirPods Pro 2 USB-C. The [one-AirPod switch](#noise-cancellation-with-one-airpod) behaves the same way on AirPods Pro 2 (A3047). The widget therefore shows your choice without waiting for a confirmation. Beta 8 and Beta 9 widgets still offer **Refresh controls** through `refreshOne`.

Apple documents [Noise Cancellation and Transparency](https://support.apple.com/en-us/108764) as the default cycle for earbuds. [AirPods Max 1](https://support.apple.com/en-euro/guide/airpods/dev3e3e8821d/27/web/27) switches between the same two modes. The guide lists Adaptive Audio for Max 2 without specifying its default cycle, so the widget uses the Max 1 cycle as a **widget default** for Max 2.

By default, [one press mutes and two end the call](https://support.apple.com/guide/airpods/dev57e5b7e58/web). Switching one action also switches the other.

AirPods report this choice with a first byte of 0 or 0x20. [CAPod at 60e5603](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/main/java/eu/darken/capod/pods/core/apple/aap/protocol/DefaultAapDeviceProfile.kt#L533-L535) saw both on the same AirPods Pro 1 in different sessions. PlasmaPods reads both and writes 0. This has synthetic coverage only.

![AirPods Pro 3 demo in Italian with a single press set to end a call and a double press to mute](images/hardware-it.png)

The other **widget defaults** follow the [demo](../src/session.rs) and [LibrePods accessibility controls](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/presentation/screens/AccessibilitySettingsScreen.kt#L130-L170). Press speed, hold duration and swipe interval start at Standard, tone volume at 80%, volume swipe on and crown reversal off. These hints never trigger a write.

**Tone volume** goes from 15% to 100%. The LibrePods maintainer [says](https://github.com/librepods-org/librepods/issues/865#issuecomment-6350903110) that a lower value returns to the previous one, in reply to a report on AirPods Pro 3. [CAPod at 60e5603](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/main/java/eu/darken/capod/pods/core/apple/aap/protocol/DefaultAapDeviceProfile.kt#L87) also stops at 15. PlasmaPods rejects lower values and ignores those saved by Beta 9 and older. Apple documents no default. The 80% comes from sessions CAPod captured on [AirPods Pro 1](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/test/java/eu/darken/capod/pods/core/apple/aap/devices/airpods/AirPodsProAapSessionTest.kt#L151), [Pro 2](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/test/java/eu/darken/capod/pods/core/apple/aap/devices/airpods/AirPodsPro2UsbcAapSessionTest.kt#L155) and [Pro 3](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/test/java/eu/darken/capod/pods/core/apple/aap/devices/airpods/AirPodsPro3AapSessionTest.kt#L148). Those pairs may not have been factory reset. This has synthetic coverage only here.

[Apple’s AirPods guide](https://support.apple.com/guide/airpods/dev68116dd52/web) describes the swipe duration setting. PlasmaPods uses 1, 2 and 3 for Standard, Longer and Longest in the widget, D-Bus and saved choices.

On **AirPods Pro 2** (A3047), switching from macOS 27.0 to Linux gave **Swipe interval** Readings of 1 for Longer and 2 for Longest with [service 863eef2](https://github.com/Lucenx9/PlasmaPods/blob/863eef2/src/lib.rs#L109-L110). For Default the service published no Reading. It discarded zero, so that observation cannot establish the byte for Default.

PlasmaPods follows the [LibrePods protocol table at 89356c0](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/control_commands.md#L134-L136) and uses 0, 1 and 2 on the wire for Pro 2. Zero for Default, outgoing commands and the mapping on other Pro 2 variants are inferences tested with synthetic packets.

Other models retain the [LibrePods Android scale at 89356c0](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/presentation/screens/AccessibilitySettingsScreen.kt#L163-L170) of 1, 2 and 3. A zero Reading also means Standard, based on [podsd at e4325ab](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/settings.rs#L114-L120), which reports zero on AirPods Pro 3 before the first change. These models still need hardware verification.

The [LibrePods feature list](https://github.com/librepods-org/librepods#feature-availability) distinguishes Android support from Linux support. Sleep detection remains experimental until a reliable event and playback response can be verified on Linux. Head gestures need motion events and an action target. Spatial audio needs motion tracking and an audio renderer. Multipoint and transparency tuning may require host identity changes. PlasmaPods does not change the Bluetooth identity, replace the system audio pipeline or offer those experimental features.

## Panel icon

- **Scroll** over the panel icon to change the AirPods' output volume in 5% steps and show Plasma’s on-screen volume display. Scrolling up also unmutes the AirPods output when muted.
- **Middle-click** the panel icon to switch to the next listening mode, following the same cycle and confirmation rules as **Next Listening Mode** below. On models without noise control, middle-click mutes or unmutes the AirPods output instead.

## Keyboard shortcuts

Assign keys in **System Settings → Keyboard → Shortcuts → PlasmaPods**. No key is assigned by default.

- **Next Listening Mode** follows the modes chosen for press and hold, in the order of the panel buttons, and skips those unavailable at the moment. Until the AirPods report that choice or you make one in PlasmaPods, it uses the [default cycle](#hardware-controls), Noise Cancellation and Transparency. While the AirPods have yet to confirm a mode, another press does nothing until the change is confirmed or times out.
- **Toggle Conversation Awareness** switches from the state shown in the panel. PlasmaPods remembers this choice and the next mode for the pair, a mode only once the AirPods confirm it. With **Pin listening settings** on, the pair reconnects with the values confirmed when you turned it on. The shortcuts for a single mode apply until the next connection.
- **Connect AirPods** and **Disconnect AirPods** do nothing if that is already the case. With several pairs in Plasma and none connected, choose one in the panel first.

With **Show listening mode changes on screen** on, Plasma also shows Conversation Awareness once the AirPods confirm it. [Some AirPods never do](#hardware-controls).

If the volume bar is on screen, PlasmaPods waits to show the latest confirmed listening mode. Each volume change on the default output or scroll on the panel icon restarts the wait. Plasma provides [no signal when the bar disappears](https://github.com/KDE/plasma-workspace/blob/v6.8.4/shell/osd.h), so the widget uses the [standard 1.8 seconds](https://github.com/KDE/plasma-workspace/blob/v6.8.4/shell/qml/OsdItem.qml#L18-L19) even if you hide the bar. With conversation volume reduction enabled, the widget allows a quarter of a second for the first volume change to arrive.

[Before Plasma 6.5](https://github.com/KDE/kglobalacceld/blob/v6.4.0/src/kserviceactioncomponent.cpp#L56), a held key runs its shortcut again and again. PlasmaPods ignores a second Conversation Awareness or disconnect press within one second and a second mode press within a quarter of a second. A key held for more than half a second can therefore advance the mode twice.

## Nearby auto-connect

With auto-connect enabled for a pair, a first free report can trigger an immediate connection. If the pair is busy, PlasmaPods waits up to two minutes from the nearby notice for a live report that indicates both availability and an open case. Time spent suspended counts toward the deadline. Repeated busy reports do not extend it. A gap of 90 seconds starts a new sighting. BlueZ [reports advertised data only when it changes](https://github.com/bluez/bluez/blob/5.88/src/shared/ad.c#L827-L847), so a reported change in signal strength also counts as a sign that the pair is still there. BlueZ [omits changes under 8 dB](https://github.com/bluez/bluez/blob/5.88/src/device.c#L7344-L7381), so a very steady signal can still look like a gap. The approach follows [podsd](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/bluetooth/le.rs#L292-L297). Time spent suspended counts toward that gap only for a live report. The two-minute cooldown between attempts still applies.

During the same sighting, the initial BlueZ value after a monitor restart or private address change cannot extend the sighting or trigger the pending attempt. If the pair becomes free at that moment and its [advertised data stays identical](https://github.com/bluez/bluez/blob/5.88/src/shared/ad.c#L827-L847), BlueZ may send no further update before the deadline. The [availability flag](https://github.com/librepods-org/librepods/blob/672e65ad36eebf21ff1c1a508066f9197ee56d17/linux-rust/src/bluetooth/le.rs#L167-L169) and lid state are inferred from the protocol and tested with synthetic packets. Hardware behavior remains unverified.

Putting an AirPod in your ear also triggers an attempt, even if the one at the opening failed. PlasmaPods must first see both out of your ears, then a live report that at least one is worn and the pair is free. If another device is using the pair at that moment, PlasmaPods leaves it there until you put the AirPods on again or a new sighting begins. PlasmaPods allows one such attempt every 30 seconds, counted from the report that triggers it. They ignore the cooldown above and the limit of one attempt per private address, so a replayed advertisement could trigger one, but only to your paired AirPods.

If you disconnect the pair while wearing it, for example from the Plasma Bluetooth menu, PlasmaPods does not reconnect it while it stays in your ears and in range. Take both AirPods out for 10 seconds or let both charge in the case first. After 90 seconds without a reported signal, for example when you come back into range or resume from a long suspend, the pair counts as a new sighting and can connect while worn. A very steady signal can look the same. **Disconnect** in PlasmaPods still turns off auto-connect until the next connection. After a loss of signal, BlueZ itself [tries to reconnect](https://github.com/bluez/bluez/blob/5.88/src/main.conf#L397-L412), seven times by default.

With **Connect automatically when nearby** on, a Bluetooth timeout on the selected pair starts a 90-second recovery window, including time asleep. PlasmaPods waits for a live nearby reading showing that you are wearing the AirPods and they are free. If **Connection Notification** is on, it announces the loss once at that point. It tries to connect after at least 8 seconds from the timeout, then allows 16 and 30 seconds between the starts of successive attempts. If all three fail, you can still connect manually. A reading that the pair is busy or no longer worn ends recovery. So does connecting another pair or disabling auto-connect. After waking up or losing the advertiser, PlasmaPods needs a fresh reading.

[BlueZ 5.83](https://github.com/bluez/bluez/blob/5.83/doc/org.bluez.Device.rst#L161-L208) can report the reason for a disconnect. Only a timeout qualifies. If the catalog becomes unavailable, PlasmaPods drops the recovery state. A remote disconnect may be deliberate, and a missing or unknown reason keeps the usual hold. The delays follow [Pods 1.0.12](https://github.com/superultrainc/pods/blob/05439c2a0493b8d24775ae30a600dd4965772fd8/crates/core/src/policy/adverts.rs#L195-L234). The window is a PlasmaPods choice. These checks use a private bus and synthetic readings. A nearby reading can be stale or replayed, and the timing on hardware remains unverified.

The wear bits follow [LibrePods](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/bluetooth/BLEManager.kt#L340-L351), and connecting when worn follows [Pods](https://github.com/superultrainc/pods/blob/05439c2a0493b8d24775ae30a600dd4965772fd8/crates/core/src/policy/adverts.rs). Tests use synthetic packets. Hardware behavior remains unverified, including whether both AirPods report the same wear state and what Max report.

## Alerts and mode changes on screen

On a fresh setup, the [widget defaults](../src/preferences.rs) turn on **Low battery alerts** and **Show listening mode changes on screen** for every pair. PlasmaPods treats a missing settings file as a fresh setup, so this includes an installation where you never changed a setting. Apple documents [battery alerts on iPhone and iPad](https://support.apple.com/en-us/119912) but no macOS default for either option. Existing settings keep saved choices. If the file lacks these options or PlasmaPods cannot read it, they are off.

## Connection card

With **Connection Notification** on, a card shows the pair's name and battery levels for about four seconds when your AirPods connect. It appears at the bottom right of the widget's screen, clear of the Plasma panel. If the case battery popup is still open, it turns into this card in the same place. A level the AirPods have yet to report shows as a dash and fills in when it arrives.

![Connection cards for AirPods Pro 2 and AirPods Max with simulated battery levels](images/connection-card-en.png)

The widget tells the service that it showed the card. Without that answer within 1.5 seconds, the service sends a desktop notification instead, for example if the widget is not in the panel or tray. The card is on screen like a volume change, so **Do Not Disturb** does not hide it. Turning off **Connection Notification** closes the card and cancels any desktop notification still waiting to go out for that pair.

## Forget a pair

Open **AirPods Settings → Device and diagnostics → Forget pair…** or, when disconnected, open the [three-dot menu beside the pair](images/disconnected-menu-it.png) and choose **Forget pair…**. Check the name before confirming **Delete data**. This permanently deletes the pair’s saved controls, preferences, listening profiles, app assignments and battery history. It stops HD capture for that pair, clears nearby readings and requests deletion of its proximity keys from KWallet. Bluetooth pairing, global widget settings and other pairs stay intact. The next time PlasmaPods identifies the pair, [new-pair microphone defaults](microphone.md) apply again, including automatic input selection. To keep HD disabled, use **Turn off HD** instead of forgetting the pair.

KWallet may ask you to unlock it even if proximity is off. If KWallet cannot confirm deletion, unlock the wallet and choose **Retry key removal**. If proximity was enabled, the private preferences file retains the pair address until deletion is confirmed so that the retry remains available after a service restart. Restarting does not unlock the wallet or retry deletion automatically. If the wallet cannot distinguish an absent entry from a failed deletion, PlasmaPods writes an empty value to that pair’s entry and asks the wallet to remove it again. It requires confirmation of both operations. To remove the keys while keeping the pair’s other settings, disable proximity instead.

## Appearance

The expanded view and settings use the same illustrations. AirPods 1 and 2 share a long stem and tall case. AirPods 3 use a shorter stem. AirPods 4, 4 ANC and 5 share an open design and compact case. Pro 1 and 2 share a silicone tip illustration. Pro 3 have a separate illustration. Both Max generations use one headphone gauge. Case artwork follows the model family, even if a different case is in use.

PlasmaPods requests the height of the visible content up to 562 logical pixels, plus the setup offer while it is shown. The shared Plasma tray can impose its own page size. Larger pages give the battery rings more room. Longer settings pages scroll.

## Verify a model

1. Pair and connect in Plasma. Compare the number in AirPods Settings to the physical model. Check readings after reconnecting.
2. Compare battery levels and charging indicators. For earbuds, try one and both ears. On Max, check that only one gauge remains.
3. Compare the visible controls to the table. Try a supported mode and verify that changing it on the device updates Plasma. Check that the selected output and audio profile stay unchanged.
4. Run `./scripts/diagnostics` and inspect the JSON before sharing it. It reports the model number and availability of readings. It omits the alias, Bluetooth address, serial numbers, keys and packet contents. It does not upload anything. If the headphones are connected but `"model": null` persists after a few seconds, report it. Controls depend on the 0x1d information packet.
5. [Report results](https://github.com/Lucenx9/PlasmaPods/issues/new) with your Plasma, BlueZ and firmware versions and which steps passed. Include no personal identifiers. Hardware confirmation applies only to the model and features tested.

## Integration references

[BlueZ battery provider registration](https://github.com/bluez/bluez/blob/5.82/src/battery.c), [UPower’s BlueZ backend](https://cgit.freedesktop.org/upower/commit/?id=ccb1b0ed96baf5937d1bc36d5b4b0c65eb873964), [PowerDevil’s UPower client](https://github.com/KDE/powerdevil/blob/Plasma/6.3/daemon/controllers/batterycontroller.cpp), [Plasma OSD](https://github.com/KDE/plasma-workspace/blob/Plasma/6.3/shell/osd.h), [KGlobalAccel action handling](https://github.com/KDE/kglobalacceld/blob/Plasma/6.3/src/kserviceactioncomponent.cpp).

[LibrePods BLE](https://github.com/librepods-org/librepods/blob/linux/rust/linux-rust/src/bluetooth/le.rs), [AACP](https://github.com/librepods-org/librepods/blob/linux/rust/linux-rust/src/bluetooth/aacp.rs), [Bluetooth ah](https://github.com/librepods-org/librepods/blob/linux/rust/linux-rust/src/utils.rs), [KWallet D-Bus](https://github.com/KDE/kwallet/blob/master/src/api/KWallet/org.kde.KWallet.xml), [paired BLE packets](https://github.com/fischejo/airpods-notify/blob/master/doc/proximity_protocol.md).
