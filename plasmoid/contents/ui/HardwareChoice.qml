import QtQuick

// Pickers, switches, sliders and the applied cycle share the same Pending edit handling.
QtObject {
    id: choice
    required property QtObject api
    required property string setting
    required property string title
    readonly property int session: api.pickerSession
    readonly property double revision: api.revision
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
    readonly property var value: inFlight[inFlight.length - 1]?.value ?? pending?.value ?? api.fallbackSettings[setting]
    readonly property string label: pending ? title + " · " + api.translate(pending.state)
                                            : api.fallbackLabel(setting, title)
    property var inFlight: []
    // SetFor and Wait are independent calls. Keep the accepted choice until Wait catches up.
    property var waiting: null
    onRevisionChanged: if (waiting && revision >= waiting.revision) waiting = null
    onSessionChanged: {
        inFlight = []
        waiting = null
        if (legacyValue >= 0) legacyTimer.restart()
    }

    function select(value, finished = null) {
        const edit = {value}
        inFlight = inFlight.concat([edit])
        const target = choice
        api.send(setting, value, (accepted, published) => {
            if (!target) return
            const index = target.inFlight.indexOf(edit)
            if (index < 0) return
            if (!accepted) {
                target.inFlight = target.inFlight.filter(item => item !== edit)
            } else {
                if (!published && target.legacyValue === value) target.legacyTimer.restart()
                target.waiting = published > target.revision ? {value, revision: published, state: "sent"} : null
                target.inFlight = target.inFlight.slice(index + 1)
            }
            if (finished) finished(accepted)
        })
    }
}
