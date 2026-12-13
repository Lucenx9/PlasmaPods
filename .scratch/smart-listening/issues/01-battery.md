# Charging and firmware

Status: resolved

Blocked by: None

Preserve optimized levels, expose device-reported controls and versions, show them in all supported languages.

- [x] Verify the behavior with isolated checks or documented evidence.
- [x] Record findings and limits.

## Comments

Protocol fixtures pass for status 5, partial and malformed frames, withheld low alerts, Pro 3 gating and unconfirmed writes. The isolated Qt test checks English and Italian, the charge percentage and pending state. No hardware writes.

LibrePods 89356c0 Android data/Packets.kt identifies status 5. AirPodsViewModel.kt and bluetooth/AACPManager.kt associate 0x3B with 1 for on and 2 for off. Apple support article 119912 and CAPod #545 distinguish the Pro 3 charge limit. It needs a valid setting report in this session. A battery reading alone cannot enable it.

Only fields 4, 5, 6 and the numeric version at 10 are public in the zero-based metadata layout. Serial and updater fields stay private.
