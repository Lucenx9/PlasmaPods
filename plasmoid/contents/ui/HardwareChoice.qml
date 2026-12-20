import QtQuick

// Pickers, switches, sliders and the applied cycle share the same Pending edit handling.
ChoiceDraft {
    required property string title
    onSessionChanged: if (legacyValue >= 0) legacyTimer.restart()
    onLegacyAccepted: value => { if (legacyValue === value) legacyTimer.restart() }
    // Older services time out mode themselves. Other choices stay in sent until a Reading.
    readonly property int legacyValue: setting !== "mode" && api.state.device?.pendingEdits === undefined
        ? (api.sent[setting] ?? -1) : -1
    readonly property Timer legacyTimer: Timer { interval: 4000 }
    Component.onCompleted: if (legacyValue >= 0) legacyTimer.restart()
    onLegacyValueChanged: {
        if (legacyValue >= 0) legacyTimer.restart()
        else legacyTimer.stop()
    }
    readonly property var pending: waiting ?? (legacyValue >= 0
        ? {value: legacyValue, state: legacyTimer.running ? "sent" : "unconfirmed"}
        : api.state.device?.pendingEdits?.[setting])
    readonly property var value: draft ?? pending?.value ?? api.fallbackSettings[setting]
    readonly property string label: pending ? title + " · " + api.translate(pending.state)
                                            : api.fallbackLabel(setting, title)
}
