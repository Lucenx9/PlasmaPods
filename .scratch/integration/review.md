# Integration review

The three independent reviews examined `ceaf122..e6cfbc2` against the [integration spec](spec.md). The notes include the subsequent fixes. Reviews were static. Verification uses isolated buses, simulated hardware and the installed KDE libraries.

## Independent review

- A disconnect from the KDE Bluetooth applet could trigger immediate reconnection. A transition to disconnected now starts a quiet period. A new popup or automatic attempt needs 90 seconds without valid advertisements. Disconnecting from the widget also inhibits automatic attempts until a manual reconnect, disabling proximity or a daemon restart.
- Sleep detection belongs to research. The setting, command and model capabilities have been removed.
- Reserved bytes in incoming control reports could hide valid settings. A fixture now exercises nonzero trailing bytes while preserving value and length checks.
- Disabled battery warnings consumed the next threshold. Only enabled warnings track charge and toggling them resets the thresholds.
- The BLE worker could repeat errors on configuration changes. It now remembers the error until registration succeeds and skips redundant inhibition updates.
- The Italian widget translates Off. A connected client can also use the forget action. Both installation guides already instruct users to log out and back in.

## Standards

The reviewer found no violations of documented rules and identified five maintenance concerns.

1. The QML mode cycle duplicated the service rule. Rust now publishes the mask separately from modes available with a single earbud.
2. QML interpreted numeric AACP positions. Rust now publishes named positions for each reported role.
3. Preference dispatch in the service and preference validation still list some of the same keys. A typed key could unify these in a later refactor.
4. Adaptive profiles repeated the same controls. They now share a single definition with explicit additions for swipe and Off support.
5. The cycle editor called a value including unconfirmed requests “reported”. It now calls it “effectiveCycle”.

## Spec

1. **Partial, line 4.** The panel summarized both earbuds. Settings now distinguishes the primary and secondary earbuds and shows independent wearing, case and disconnected states.
2. **Partial, lines 4 and 7.** Running the desktop commands directly missed registration. The package check now also queries KGlobalAccel on a private X display when its test dependencies are installed.
3. **Scope, line 6.** Removed sleep detection from the delivery.
4. **Scope, line 4.** The feasibility study included a working BlueZ battery provider. Kept it as an explicit per-device opt-in, disabled by default. Display in Plasma depends on UPower. This path still needs hardware validation.
5. **Incorrect behavior, lines 4 and 5.** An AACP retry could overwrite a manual change. The service now claims the preset once per Bluetooth connection and tracks connected devices across AACP retries.
6. **Incorrect behavior, line 5.** A failed request for proximity keys could leave consent enabled. The service now validates the request and sends it successfully before saving the setting.

Standards had five maintenance findings, chiefly the duplicated mode rules. Spec had six findings, the most serious being automatic restoration after an AACP retry.
