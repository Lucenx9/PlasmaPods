# BLE case

Status: resolved

Blocked by: None

Recognize the lid transition, show a transient animated native popup and timestamped nearby data, revoke on disable.

- [x] Verify the behavior with isolated checks or documented evidence.
- [x] Record findings and limits.

## Comments

The service keeps each opted-in pair’s latest usable levels and charging flags in memory for 15 minutes. A change updates them immediately. Identical reports refresh the timestamp at most once every 10 seconds. The offline panel labels the local time of the BLE reading. Active session values stay independent. Forgetting the pair clears its snapshot before the D-Bus reply.

The lid bit follows LibrePods Android BLEManager.kt. A clear bit 3 in manufacturer payload byte 8 indicates open. After review, the initial nearby notice remains available with animation enabled. Cached manufacturer data cannot seed a transition or populate the offline panel. A live open report following a closed reading less than 90 seconds old can trigger the Plasma widget. A case already open when scanning starts, missing packets, or a suspended widget can leave the event unseen. BLE cannot authenticate a lid event. It grants no permissions.

Protocol bytes, the private simulated Bluetooth adapter and KWallet, and Qt Quick checks in English and Italian passed. The demo uses proximity and lidPopup enabled, then disconnect, demoLid 0 and demoLid 1. Verified the transient presentation and opt-out on the offscreen Qt backend. Actual hardware, compositor placement and focus behavior remain unverified.
