# AirPods compatibility

All profiles are **experimental**. The checks use synthetic packets, including examples based on the [LibrePods metadata format](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/docs/AAP%20Definitions.md#metadata). No model has passed the full hardware checklist yet. The numbers follow [Apple’s identification guide](https://support.apple.com/en-us/109525). The controls below describe what PlasmaPods offers when it recognizes a model. Available settings can vary with firmware.

| Profile | Model numbers for `./scripts/demo` | Listening controls | Test status |
|---|---|---|---|
| AirPods 1 | A1523 A1722 | None | Simulated |
| AirPods 2 | A2032 A2031 | None | Simulated |
| AirPods 3 | A2565 A2564 | None | Simulated |
| AirPods 4 | A3053 A3050 A3054 | None | Simulated |
| AirPods 4 ANC | A3056 A3055 A3057 | Adaptive | Simulated |
| AirPods 5 | A3531 A3532 A3533 A3439 A3440 A3441 | Adaptive | Simulated |
| AirPods Pro 1 | A2084 A2083 | ANC and Transparency | Simulated |
| AirPods Pro 2 | A2931 A2699 A2698 A3047 A3048 A3049 | Adaptive | Simulated |
| AirPods Pro 3 | A3063 A3064 A3065 | Adaptive | Simulated |
| AirPods Max 1 | A2096 A3184 | ANC and Transparency | Simulated |
| AirPods Max 2 | A3454 | Adaptive | Simulated |

Adaptive includes ANC, Transparency, Adaptive Audio, Personalized Volume and Conversation Awareness. Max uses a single battery gauge. An unknown device retains available readings and host audio controls. Device settings stay hidden until the service receives a recognized model number. The Bluetooth name never selects a profile. Support requires BlueZ to advertise AACP and the headphones to answer the handshake.

The model list and Adaptive features follow Apple’s [model guide](https://support.apple.com/en-us/109525) and [listening feature guide](https://support.apple.com/en-us/104979). The exact Max controls, single-ear ANC on AirPods 4 ANC and 5, microphone selection and press duration on AirPods 3–5 are inferred. Older firmware may ignore commands. D-Bus rejects unavailable modes even if the last reported mode matches the request.

## Appearance

The expanded view and settings use the same illustrations. AirPods 1 and 2 share a long stem and tall case. AirPods 3 use a shorter stem. AirPods 4, 4 ANC and 5 share an open design and compact case. Pro 1 and 2 share a silicone tip illustration. Pro 3 have a separate illustration. Both Max generations use one headphone gauge. Case artwork follows the model family, even if a different case is in use.

PlasmaPods requests the height of the visible content up to 562 logical pixels. The shared Plasma tray can impose its own page size. Larger pages give the battery rings more room. Longer settings pages scroll.

## Verify a model

1. Pair and connect in Plasma. Compare the number in AirPods Settings to the physical model. Check readings after reconnecting.
2. Compare battery levels and charging indicators. For earbuds, try one and both ears. On Max, check that only one gauge remains.
3. Compare the visible controls to the table. Try a supported mode and verify that changing it on the device updates Plasma. Check that the selected output and audio profile stay unchanged.
4. Run `./scripts/diagnostics` and inspect the JSON before sharing it. It reports the model number and availability of readings. It omits the alias, Bluetooth address, serial numbers, keys and packet contents. It does not upload anything. If the headphones are connected but `"model": null` persists after a few seconds, report it. Controls depend on the 0x1d information packet.
5. [Report results](https://github.com/Lucenx9/PlasmaPods/issues/new) with your Plasma, BlueZ and firmware versions and which steps passed. Include no personal identifiers. Hardware confirmation applies only to the model and features tested.
