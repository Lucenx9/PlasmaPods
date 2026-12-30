# Adaptive Audio on Mac and in PlasmaPods

Reviewed PlasmaPods 0.1.0-beta.9 at `9ab35d82` on 2026-12-30. **The widget sends the values its labels promise.** The two ends appear in the opposite order in Apple’s macOS 27 example. The local tests cover the widget and the Rust service. They do not measure sound from physical AirPods.

| Listening preference | PlasmaPods | AACP `0x2E` value | macOS 27 example |
| --- | --- | --- | --- |
| Hear less of the surroundings | Left · Less noise | 100 | Right · Noise Cancellation icon |
| Hear more of the surroundings | Right · More noise | 0 | Left · Transparency icon |

The Mac column is an inference from the [macOS 27 guide](https://support.apple.com/it-it/guide/airpods/dev9812f5cc3/27/web/27) and [Apple’s screenshot](https://cdsassets.apple.com/live/7WUAS350/images/airpods/macos-27-golden-gate-menu-bar-airpods-listening-mode-adaptive-slider.png). The dotted ring on the left matches Transparency and the solid ring on the right matches Noise Cancellation. The AACP values come from the [LibrePods Pro 2 observations](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/AAP%20Definitions.md#L248-L262).

## What Apple documents

[Apple Support in English (2026-09-14)](https://support.apple.com/en-us/104979) and [Italian (2026-09-21)](https://support.apple.com/it-it/104979) list AirPods 4 (ANC), both AirPods 5 models, Pro 2, Pro 3 and Max 2. Adaptive blends Transparency with Noise Cancellation as the surroundings change. The slider adjusts how much outside sound gets through while Adaptive remains active. Personalized Volume controls media volume separately.

On [macOS 27](https://support.apple.com/it-it/guide/airpods/dev6d977ff21/27/web/27), wear the connected AirPods and choose **System Settings → AirPods → Listening Mode → Adaptive**. The slider is also available under **Control Center → Sound → AirPods → Adaptive**. Apple says settings follow the AirPods when switching devices. It gives no slider-specific reconnect or restart guarantee.

[Firmware 6A300/6A301](https://support.apple.com/en-us/106340) introduced Adaptive on Pro 2 with macOS Sonoma. The [macOS 26 guide](https://support.apple.com/it-it/guide/airpods/dev6d977ff21/26/web/26) describes the adjustment in AirPods settings. Those sources do not establish which macOS release first offered the slider.

Apple’s [Pro 3 data sheet (June 2026, p. 5, note 11)](https://regulatoryinfo.apple.com/cwt/api/ext/file?fileId=hearingProtection%2FA3063_A3064_HP_DS_EN-352_EN_LS_1782991137741.pdf#page=5) reports distinct attenuation estimates at minimum, default and maximum. This supports an acoustic effect on that model. Apple gives neither a numeric slider default nor a count of selectable positions in these sources.

## How PlasmaPods handles the setting

- **Direction and range.** [LibrePods 89356c0](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/AAP%20Definitions.md#L248-L262) reports three Apple positions (0, 50, 100) on Pro 2 USB-C firmware 7A305. Its [Android control](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/presentation/screens/AdaptiveStrengthScreen.kt#L93-L113) accepts intermediate values. [podsd bbe1436](https://github.com/madeitdisfar/podsd/blob/bbe14364d822ee06262ba4e7fb959ca9553482b4/src/settings.rs#L147-L152) also accepts 0–100. These observations cannot establish the number of steps in current macOS or how many levels sound distinct.
- **Input.** [Listening.qml](../../plasmoid/contents/ui/Listening.qml#L174-L192) shows the control for supported models in Adaptive mode. It converts between position and level with `100 − value` in both directions. [PairSlider](../../plasmoid/contents/ui/PairSlider.qml#L69-L118) commits a drag on release and moves one unit per arrow or accessibility action. See [Qt 6.8.2 release handling](https://github.com/qt/qtdeclarative/blob/v6.8.2/src/quicktemplates/qquickslider.cpp#L147-L180).
- **Command.** [Bridge](../../plasmoid/contents/ui/Bridge.qml#L307-L322) sends the choice to the current pair with `SetFor` and `remember.level`. The [Rust encoder](../../src/lib.rs#L247-L264) places the [validated level](../../src/lib.rs#L164) at offset 7 in the [11-byte frame](../../tests/common/listening_profiles.rs#L9-L11). The [service](../../src/session/commands.rs#L311-L345) skips a write if the value is already confirmed.
- **Reconnect.** PlasmaPods [saves manual choices per pair](../../src/session/controls.rs#L52-L88), including zero, unless a pinned preset covers the setting. On [Bluetooth reconnect](../../src/session/controls.rs#L220-L243) the [saved level can replace a different value](../../src/session/controls.rs#L313-L333) chosen on a Mac. Keep the saved values intact if changing the widget layout. Matching Apple’s example would require swapping the labels and changing both conversions together.
- **Display.** Without a Reading or saved choice, [Bridge](../../plasmoid/contents/ui/Bridge.qml#L62-L74) displays 50 as a **widget default**. This agrees with [podsd’s reported default](https://github.com/madeitdisfar/podsd/blob/bbe14364d822ee06262ba4e7fb959ca9553482b4/README.md#L238-L256). Displaying it sends nothing. A Reading takes precedence over that fallback.
- **Confirmation.** A write can succeed without an immediate Reading. If still waiting, [the service requests Readings 350 ms after the last write](../../src/session/controls.rs#L139-L154). After [four seconds](../../src/edits.rs#L9-L11) without a Reading the [Pending edit](../../docs/adr/0002-session-owns-pending-edits.md) becomes unconfirmed. When available, [Refresh controls](../../plasmoid/contents/ui/RefreshButton.qml) reopens the control session. The handle alone cannot establish what the AirPods applied.

## Verification

The [widget direction test](../../tests/qml/tst_widget.qml#L655-L665) and [slider interaction tests](../../tests/qml/tst_hardwaresliders.qml) passed. The [demo confirms writes immediately](../../src/session/commands.rs#L337-L345), so the [session tests](../../tests/pending_edits.rs#L360-L376) inject delayed Readings separately.

Two temporary checks exercised the unmodified application with Rust 1.94.0 and Qt 6.8.2.

- On a private D-Bus session, clicks at 0, 25, 50, 75 and 100 produced levels 100, 75, 50, 25 and 0. The mode stayed Adaptive and media volume stayed unchanged. Switching modes and pairs restored the correct visibility and value. The probe passed in English and Italian with Fusion and KDE styling. Removing the conversion in a temporary copy failed at the left endpoint with `x=0 expected level=100`.
- Synthetic frames covered every integer from 0 to 100 for A3048, A3063, A3056, A3531, A3439 and A3454. The service rejected 101–255 and refused writes on A2096, A3053 and A2084. Tests also covered a delayed Reading for an earlier write, expiry, recovery and a conflicting Reading. Both Rust checks failed with the fixture reversed and passed with the original fixture.

The [physical Pro 2 check](../plasma/issues/01-airpods-pro-2.md) remains open. To distinguish an unconfirmed write from a small audible change, compare the two ends in the same steady, comfortable background sound. Keep media volume fixed, check for a fresh Reading at each end and restore the original choice. Record the model and firmware alongside the listening result.
