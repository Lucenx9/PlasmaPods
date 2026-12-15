import QtQuick
import QtQuick.Controls as QQC

QQC.Slider {
    required property Bridge api
    required property real reportedValue
    required property string setting
    property bool inverted: false
    property bool known: true
    readonly property string pair: api.ready ? api.current : ""
    property bool canceled: false
    property bool modified: false
    property int revision: 0
    // SetFor may finish before Wait delivers the new value.
    property int requested: -1
    readonly property real targetValue: requested < 0 ? reportedValue : requested
    property bool sending: false
    readonly property bool awaitingReport: api.sent[setting] !== undefined || (requested >= 0 && !sending)
    // Wait may still deliver earlier targets after the last SetFor succeeds.
    property var earlierTargets: []
    onRequestedChanged: if (requested < 0) earlierTargets = []
    readonly property real confirmedValue: {
        if (!api.supports(setting)) return reportedValue // Host volume
        const device = api.state.device
        const amount = device.settings?.[setting]
        // Clearing a sent hint can confirm even an unchanged device value.
        if (amount === undefined || device.sent?.[setting] !== undefined) return -1
        return inverted ? 100 - amount : amount
    }
    onConfirmedValueChanged: {
        if (confirmedValue < 0 || requested < 0) return
        // After a reversal the same value can also be an earlier step.
        // Prefer the latest target because Wait can skip intermediate states.
        const index = confirmedValue === requested ? -1 :
            earlierTargets.findIndex(target => target.amount === confirmedValue)
        if (index >= 0) {
            earlierTargets.splice(0, index + 1)
        } else if (!sending || confirmedValue === requested) {
            requested = -1
        }
    }
    // A rounded device value may never produce a change notification.
    Timer {
        id: readback
        interval: 4000
        onTriggered: requested = -1
    }
    from: 0
    to: 100
    stepSize: 0
    property int repeatStep: 0
    Keys.onLeftPressed: event => step(-1, event.isAutoRepeat)
    Keys.onRightPressed: event => step(1, event.isAutoRepeat)
    value: targetValue

    function step(delta, repeat) {
        if (pressed || (repeat && repeatStep !== delta)) return
        repeatStep = delta
        commit(Math.max(0, Math.min(100, Math.round(value) + delta)))
    }

    function restore() {
        value = Qt.binding(() => targetValue)
    }
    function commit(amount) {
        modified = false
        if (canceled || !visible || !api.ready || (known && amount === targetValue && !api.isDefault(setting))) {
            restore()
            return
        }
        if (requested >= 0) earlierTargets.push({version: revision, amount: requested})
        const version = ++revision
        readback.stop()
        sending = true
        requested = amount
        api.send(setting, inverted ? 100 - amount : amount, accepted => {
            if (version !== revision) {
                if (!accepted) earlierTargets = earlierTargets.filter(target => target.version !== version)
                return
            }
            sending = false
            if (accepted && requested >= 0) {
                readback.restart()
                return
            }
            requested = -1
            if (!pressed) restore()
        })
    }

    // SetFor uses the selection at send time. Never carry a drag or a held key across pairs.
    onPairChanged: {
        repeatStep = 0
        revision++
        readback.stop()
        sending = false
        requested = -1
        if (pressed) canceled = true
        else restore()
    }
    onPressedChanged: {
        if (pressed) {
            canceled = false
        } else {
            if (modified || canceled) commit(Math.round(value))
            canceled = false
        }
    }
    onMoved: {
        modified = true
        if (!pressed) commit(Math.round(value))
    }
}
