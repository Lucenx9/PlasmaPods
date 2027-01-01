# Conversation Awareness: Apple and PlasmaPods

Reviewed PlasmaPods at `fab4bc9` on 2027-01-01. **Lower the volume by default on fresh setups, do not guess what is spoken, and drop the 30-second limit when the AirPods report the end of speech.** Nothing here was tested on AirPods. Apple publishes no volume figure, so any starting level is a widget default.

| Difference | Apple | PlasmaPods | Recommendation | Confidence |
| --- | --- | --- | --- | --- |
| Lower the volume by default | Yes, amount unpublished | No, until you choose a level | **Follow** on fresh setups, at 60% relative | High on lowering, low on the number |
| Pause spoken media only | Yes, after a few seconds | One action for everything | **Keep** | High |
| Resume after a speech pause | When the conversation ends, no limit stated | Opt-in, within 30 s | **Follow partly**: reported end only, keep the opt-in | Medium-high |

## What Apple does

[Apple’s guide](https://support.apple.com/guide/airpods/adjust-listening-mode-settings-dev6d977ff21/web) says media volume lowers when you start speaking. Spoken media “pauses after a few seconds”. Media stays low or paused while the conversation continues, then returns to its previous level. [Apple Support (2026-09-14)](https://support.apple.com/en-us/104979) adds no number, timing or default.

Two hands-on reports agree, both from 2023 software and timed by feel:

- [Engadget](https://www.engadget.com/airpods-pro-adaptive-audio-preview-automatically-adjusting-to-your-day-130051605.html) saw podcasts get quieter, then pause a few seconds later, in Pocket Casts too. Volume returned about three seconds after speech.
- [Gear Patrol](https://www.gearpatrol.com/audio/airpods-pro-new-features/), which interviewed an Apple vice president, sometimes waited about five seconds.

## 1. Default volume

**I found no credible figure for how far or how fast Apple lowers the volume.** Support pages, AVAudioSession docs and searches for measurements gave none. Apple’s patent [US 11,822,367](https://patents.google.com/patent/US11822367B2/en) ducks music to a gain of 0.5 over a transition period. That is an example in a patent, not evidence of the shipped value.

| Implementation | Out of the box | Level held during speech |
| --- | --- | --- |
| [podsd](https://github.com/madeitdisfar/podsd/blob/bbe14364d822ee06262ba4e7fb959ca9553482b4/src/conversation.rs#L21-L46) | On | 15 dB down, at most 35% |
| [Pods](https://github.com/superultrainc/pods/blob/06c4f514f4cc0a747ab2e6cf6ed77fbf4f93f595/crates/core/src/policy/ducking.rs#L13) | On | 20% of the original |
| [LibrePods Linux](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/linux/media/mediacontroller.cpp#L121-L125) | On | 20% of the original |
| [LibrePods Android](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/services/AirPodsService.kt#L458-L489) | On | 43% of the original |
| [CAPod](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/main/java/eu/darken/capod/profiles/core/ReactionConfig.kt#L16-L18) | **Off** | 50% of the original, if chosen |

**The PlasmaPods label overstates the level.** Status 2 [multiplies the choice by 3/5](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/audio/conversation.rs#L34-L36). CAPod [captured 1 then 2 at the start of speech](https://github.com/d4rken-org/capod/pull/601), followed by silence, so the second level is the one that holds. Choosing 60% therefore settles at 36%, and 40% at 24%. podsd and Pods treat both statuses alike.

**Percentages compare with other Linux tools, but not as decibels.** [PulseAudio maps volume cubically](https://github.com/pulseaudio/pulseaudio/blob/5ec2aec56abe49d114238f45d20ef1cebcf9b75c/src/pulse/volume.c#L265-L275), so 60% is −13 dB and 36% is −27 dB in software. The patent’s 0.5 gain would be about 79%. With Bluetooth hardware volume, [PipeWire sends the percentage itself](https://github.com/PipeWire/pipewire/blob/8ccd870b341be2ab02fb406b311f8d7f22d6a82d/spa/plugins/bluez5/defs.h#L807-L827). The AirPods then choose the loudness, and that curve is unmeasured.

**Start at 60% relative.** It is the gentlest existing choice, and its held level sits between the 20% and 43% above. A cap does nothing if you already listen below it. The main risk is false triggers from coughs or singing, now audible without a choice on Linux. This only affects people with Conversation Awareness on. Listen on real AirPods before release.

## 2. Spoken media

**Apple does not say how it decides.** [`spokenAudio`](https://developer.apple.com/documentation/avfaudio/avaudiosession/mode-swift.struct/spokenaudio) lets podcast apps declare speech so that they pause for another app’s prompt. Its page does not mention Conversation Awareness and lists no native macOS support. The patent allows metadata or analysis of the sound. A link to either is inference.

Linux has no equivalent signal:

- **Roles.** [PulseAudio](https://www.freedesktop.org/software/pulseaudio/doxygen/proplist_8h.html) and [PipeWire](https://docs.pipewire.org/page_man_pipewire-props_7.html) define music, video and others, but no podcast or speech role.
- **Players.** mpv [sends no role by default](https://github.com/mpv-player/mpv/blob/26d96d4092fd89037b14eb8cf6d873bda23e0a05/DOCS/man/options.rst#L2458-L2464), and would call an audio-only podcast “Music”. VLC [defaults to “video”](https://github.com/videolan/vlc/blob/ed2f1406e3381b097428f32ec77e4e50c42dcbf3/src/libvlc-module.c#L1668). Chromium’s PulseAudio code [sets only an icon name](https://github.com/chromium/chromium/blob/8999019bf9f61c533df6c1aa85d6172679e0e0fc/media/audio/pulse/pulse_util.cc#L590).
- **MPRIS.** The [metadata fields](https://www.freedesktop.org/wiki/Specifications/mpris-spec/metadata/) include an optional genre but no content type. [Chromium](https://github.com/chromium/chromium/blob/8999019bf9f61c533df6c1aa85d6172679e0e0fc/components/system_media_controls/linux/system_media_controls_linux.cc#L560-L576), [Firefox](https://github.com/mozilla-firefox/firefox/blob/34584aaaffc35358be189d67cf7fea3064e4da8d/widget/gtk/MPRISServiceHandler.cpp#L809-L844), [Kasts](https://github.com/KDE/kasts/blob/f94fe559de39558e4964aec70b15e0e3e56d04c4/src/kmediasession/mpris2/mediaplayer2player.cpp#L472-L484) and [GNOME Podcasts](https://gitlab.gnome.org/World/podcasts/-/blob/b3ee9981431fb5856ae689d2e4de2f81843e09f5/podcasts-gtk/src/player_mpris.rs#L185-L194) publish no genre.
- **Desktop IDs.** These can identify dedicated podcast apps, but not browsers or mixed players. I did not check Spotify.

No implementation reviewed separates the two. A list of podcast apps would cover few listeners and behave differently in a browser. A wrong guess stops music. Keep the explicit **Pause playback** choice, and revisit if users ask for per-app rules.

## 3. Resume limit

Apple states no limit. CAPod is often quoted as having a two-minute one, but [that applies only when it infers the end](https://github.com/d4rken-org/capod/blob/60e560366443eb527559e85c80b90653d71e7bcc/app/src/main/java/eu/darken/capod/reaction/core/conversation/ConversationReaction.kt#L551-L557). A reported end resumes at any age. The five-minute backstop restores volume but never playback, because surprise playback is worse than a stranded pause.

**No reason for 30 seconds is recorded for speech.** The limit [arrived with ear-removal resume](https://github.com/Lucenx9/PlasmaPods/commit/1051ea222ffd56e76e4e221914463bd29aaa3265), and [speech pauses later reused that ticket](https://github.com/Lucenx9/PlasmaPods/commit/4d5737b273b7027f8d9a5f84979ad9769657ad86). [Issue #32](https://github.com/Lucenx9/PlasmaPods/issues/32) then preserved it. CAPod recorded silent stretches of 21 to 32 seconds, so ordinary conversations can outlast it.

Allow resume on statuses 4, 6 and 7 for up to five minutes after the last report, matching [the volume limit](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/audio/conversation.rs#L265-L268). Keep 30 seconds when the end is inferred after a lost channel, and keep every player, track, stream and output check. Three details matter:

- The [pause monitor](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/audio/playback.rs#L492) also stops at 30 seconds, and its end cancels the ticket.
- A repeated start [after 60 seconds](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/audio/playback.rs#L904-L925) discards the ticket.
- Chromium [closes idle outputs after five seconds](https://github.com/chromium/chromium/blob/8999019bf9f61c533df6c1aa85d6172679e0e0fc/media/audio/audio_manager_base.cc#L40). PlasmaPods requires the original stream, so a longer limit probably will not help Chrome. This is inference.

## Saved preferences and version skew

| State | Distinguishable today? | Proposed result |
| --- | --- | --- |
| No settings file | Yes | New default |
| Explicit **Unchanged** | **No**, saved as `duck: 0` | Unchanged |
| File exists, never chosen | **No**, also `duck: 0` | Unchanged |

Every save writes `duck`, and [changing any pair setting copies all defaults](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/preferences.rs#L358). Migrating zeros would override people who chose **Unchanged**. Set the value only in the [missing-file branch](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/preferences.rs#L283-L293), as [#431](https://github.com/Lucenx9/PlasmaPods/pull/431) did for alerts. Someone who never saved a setting also counts as new. Unreadable files must stay at 0.

- **Trap.** Loading [resets the default mode to 0](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/preferences.rs#L226). Without a change there, 60% relative becomes a 60% cap after a restart.
- **Default level.** Old widgets and services already understand mode 1 and 60, so the state format does not change.
- **Spoken mode.** A new `duck_mode` 3 would be [reset to Unchanged](https://github.com/Lucenx9/PlasmaPods/blob/fab4bc9/src/preferences.rs#L400-L405) by an older service.
- **Resume label.** The widget promises “within 30 s”. A new widget needs a service capability field before changing that text. An old widget would understate the new limit.

## Still unverified

- Apple’s level, fade and spoken-media rule, including on a Mac.
- AirPods loudness at each percentage, and the 1 then 2 sequence on every model.
- Whether players keep their paused stream for minutes.
