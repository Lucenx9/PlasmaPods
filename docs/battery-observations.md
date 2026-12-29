# AirPods battery freshness

Sources checked on 20 December 2026. Even while the AirPods are connected, the last case measurement can be older than either earbud measurement.

## What Apple documents

[Apple’s charging guide](https://support.apple.com/en-us/119912) (13 October 2026) says to open the lid or remove the buds, hold them near the Mac and check **Control Center → Sound**. Its [Mac example](https://cdsassets.apple.com/live/7WUAS350/images/airpods/macos-tahoe-control-center-sound-airpods-battery-level.png) shows two earbuds and a case separately, even at 100% each. [AirPods Max](https://support.apple.com/en-us/118262) have one headphone level. The [macOS 27 guide](https://support.apple.com/guide/airpods/devde25a4bbe/web) also describes checking worn, connected AirPods in the Bluetooth menu.

These guides give no refresh interval, cache lifetime or rule for a missing case. Apple’s [Bluetooth API](https://developer.apple.com/documentation/IOBluetooth/IOBluetoothDevice) distinguishes pairing from a current connection. Its inquiry and service discovery dates cannot establish the age of a battery measurement.

## Mac observations on 20 December 2026

On macOS 27.0 (26A428), we sampled the Bluetooth list with `system_profiler -json SPBluetoothDataType` while two pairs were nearby. Only the connection state and battery fields are needed to repeat the comparison. Keep the raw output private.

| Observation | Result |
|---|---|
| Before connecting | One pair had three battery levels while disconnected. The other initially had none, then showed all three before connecting. |
| Both connected | The two sets of levels changed independently. Only one pair was the default audio output in `SPAudioDataType`. |
| One pair returned to its case | At the first disconnected sample, both buds were at 100% and the case at 48%. The fields were still present 23 seconds later and absent at 44 seconds. The other pair stayed connected. |

This was one observation of System Information. It cannot establish the time of the last radio packet, the source of each value or a fixed macOS timeout. PlasmaPods keeps its own 15-minute retention policy.

## Implementation evidence

- **Mac.** [AirBattery 134e02f](https://github.com/lihaoyun6/AirBattery/blob/134e02f2861f933b862b2b6a9562a7f55e505e97/AirBattery/BatteryInfo/MagicBattery.swift#L233-L290) reads optional case, left and right percentages from the connected list in a System Information snapshot. It assigns its own read time. Repeating that query cannot establish when the case last measured its charge.
- **AACP.** [LibrePods 89356c0 on Linux](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/linux/battery.hpp#L45-L120) identifies components by ID and retains earlier values for omitted or disconnected components. Its [Android parser](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/data/Packets.kt#L35-L46) distinguishes charging (1), not charging (2), disconnected (4) and optimized charging (5). These are reverse-engineered interpretations.
- **Case.** [podsd e4325ab](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/state.rs#L33-L41) preserves a last-known level and time while clearing live and charging flags. Its authors [observed a separate AirPods Pro 3 case advertisement](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/bluetooth/le.rs#L112-L123) and compared it with an iPhone. Their [90-second timeout](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/hub.rs#L247-L254) applies to that source. [PlasmaPods](../src/proximity/wire.rs#L17-L36) accepts a different BLE record.
- **Lid.** On AirPods Pro 3, podsd [saw both AirPods advertise in turns](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/hub.rs#L428-L436), and one outside the case [kept repeating its last lid state](https://github.com/madeitdisfar/podsd/blob/e4325ab6c85187e7d7bb37e3d56d2ba695c9467c/src/bluetooth/le.rs#L71-L78). After a closed report, PlasmaPods ignores an AirPod that still reports open with the [opening count](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/linux/ble/blemanager.cpp#L204-L207) it sent before. This was tested with synthetic readings. The popup can still repeat if that AirPod changed its private address, or if its only earlier report was the cached value that BlueZ returns when a scan starts.

## PlasmaPods evidence from synthetic tests

| Input | Result |
|---|---|
| [86% left, 92% right, 64% case charging, then only the buds](../tests/protocol.rs#L4-L19) | The case stays at 64% with its previous charging flag. Explicit unavailability then clears both. |
| [Zero, missing or optimized](../tests/qml/tst_tooltip.qml) | The tooltip distinguishes 0%, — and Optimized. A [status 5 fixture](../tests/protocol.rs#L254-L270) preserves the percentage and suppresses a low alert. |
| [Charging flags with a missing case level](../tests/qml/tst_chargeindicators.qml) | The case shows — without a charging icon or Optimized label. The left AirPod still shows 0% charging and the right shows 80% optimized. Compare the demo in English ([before](images/charge-before-en.png), [after](images/charge-after-en.png)) or Italian ([before](images/charge-before-it.png), [after](images/charge-after-it.png)). |
| [Charging starts and stops](../tests/qml/tst_chargeindicators.qml) | Each percentage stays centered over its bar. Compare the right AirPod at 90% in the case card [before](images/nearby-charging-before-it.png) and [after](images/nearby-charging-after-it.png). |
| [Nearby reading](../src/proximity/wire.rs#L157-L173) | 47% left, 90% right charging, case unknown. The [service](../src/proximity/readings.rs#L111-L155) ignores initial cached BlueZ data and retains observations for [up to 15 minutes](../src/proximity/readings.rs#L10). The [widget](../plasmoid/contents/ui/NearbyReadings.qml) labels the BLE time when the Session is not ready. |

The service [tracks which components arrived](../src/battery.rs#L40-L72) but [omits `reported` from JSON](../src/lib.rs#L47-L55). The widget cannot date each component. A [Battery history](../src/history.rs#L128-L155) timestamp dates the whole snapshot, including retained levels. [Discharge estimates](../src/battery/discharge.rs#L8-L17) use only newly reported components. [Session reset](../src/session.rs#L175-L195) clears live values and estimates.

## Battery history chart

In **AirPods Settings → Battery history**, turn on **Save battery history** to keep up to 48 snapshots for this pair on this computer. The first snapshot shows the exact levels. From the second snapshot, the [chart](../plasmoid/contents/ui/HistoryChart.qml) shows the earbuds and case together, or a single line for AirPods Max.

Move the pointer over the chart or use the arrow keys to inspect a snapshot. The date, time and battery levels above the chart follow the selection. Click or tap to keep a snapshot selected. Select it again or press **End** to return to the newest snapshot.

The estimates below the chart always refer to the current Session. **Time left** is an estimate in hours and minutes. **Drain** is the drop in battery percentage points per hour. If only one earbud has an estimate, the other shows **—**.

For each earbud, the estimate needs three fresh readings at distinct times spanning at least 15 minutes and a drop of at least three percentage points. It compares the latest reading with the oldest one in the preceding hour of continuous discharge. Readings less than a minute apart count even when the chart has no separate snapshot for them. The service keeps at most one reading per second in memory for this calculation.

A missing level leaves a gap and shows **—**. A measured zero shows **0%**. The chart normally spaces snapshots by elapsed time. If the clock goes backwards or readings are more than 15 minutes apart, the chart breaks the lines there and spaces snapshots evenly in recording order. This display rule uses the same interval as [discharge estimates](../src/battery/discharge.rs). The snapshots contain no connection events.

**Clear history…** deletes the saved readings for this pair and leaves the recording setting unchanged. Turning off **Save battery history** deletes the readings and stops recording. Both actions ask for confirmation when there is data to delete. If deletion fails, you can retry while recording is off. Starting again also asks before removing any remaining data.

Compare the same simulated readings in the narrow widget in [English before](images/history-layout-before-en.png) and [after](images/history-layout-after-en.png), or [Italian before](images/history-layout-before-it.png) and [after](images/history-layout-after-it.png).

## Tray tooltip

While disconnected, the [tooltip](../plasmoid/contents/ui/Bridge.qml) shows the selected pair’s last Nearby reading and its local observation time. If no pair is selected, it shows the most recent reading and identifies the pair by name. Open the panel to see all pairs. Charging labels describe the observation at that time. Reconnecting replaces the entire observation with Session data, even if the case level is missing.

The demo below uses two pairs named AirPods Pro 2 on a Plasma 6.3.6 panel. The number in parentheses identifies the same pair before and after reconnecting.

![English tooltip with the second pair’s last BLE reading](images/nearby-tooltip-en.png)
![Italian tooltip with the same reading](images/nearby-tooltip-it.png)

## Further work on individual components

Keep separate gauges and show — for an unknown level. If retaining a previous value, label it **Last known** with the time that component was received. Omit current charging or optimized indicators for historical values. An update to one bud should never refresh the case’s time. Keep [Nearby readings](../GLOSSARY.md) separate from Session controls and preserve opt-in history. These are design recommendations. The evidence does not establish a universal expiry time or how every Mac and firmware combination handles lid closure.
