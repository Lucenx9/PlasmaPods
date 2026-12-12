# Verify pair selection and controls on the panel

Status: resolved

Verify stale selections, migration, switching pairs, unsupported modes, missing readings, duplicate names and fixed panel size. Use simulated D-Bus, BlueZ and QML tests in English and Italian.

## Answer

Private BlueZ and D-Bus tests verify selection and stale requests. Qt Quick covers menu actions, duplicate names, charge fallback and panel size. The KDE demo switched between Pro 2 and Max in a private display session. Physical switching still needs hardware verification.
