import QtQuick
import QtQuick.Controls as QQC

QQC.Slider {
    required property Bridge api
    required property real reportedValue
    required property string setting
    property bool inverted: false
    property bool known: true
    property bool available: true
    readonly property string pair: api.ready && available ? api.current : ""
    property bool canceled: false
    property bool modified: false
    // Until Wait catches up, rejecting one SetFor must preserve the preceding edit.
    property var requests: []
    readonly property var latest: requests[requests.length - 1]
    readonly property real targetValue: latest?.amount ?? reportedValue
    readonly property int sentValue: api.sent[setting] ?? -1
    readonly property var savedValue: api.state.savedControls?.[setting]
    // Like other device controls, a sent hint without a local edit counts
    // as sent only during the readback window, then as unconfirmed.
    readonly property bool awaitingReport: (latest === readback.target && latest !== readback.matched) ||
        (sentValue >= 0 && (!!latest || sentReadback.running))
    readonly property real confirmedValue: {
        if (!api.supports(setting)) return reportedValue // Host volume
        const device = api.state.device
        const amount = device.settings?.[setting]
        // Clearing a sent hint can confirm even an unchanged device value.
        if (amount === undefined || sentValue >= 0) return -1
        return inverted ? 100 - amount : amount
    }
    // Wait may deliver both the sent value and the report before SetFor returns.
    onSentValueChanged: {
        if (sentValue < 0) return
        sentReadback.restart()
        // Wait can skip sends. A hint for 62 followed by 61 identifies the
        // last 61 in 61 → 62 → 61, but a lone 61 can still be the first.
        const index = requests.findIndex(request => !request.sent && request.value === sentValue)
        for (let i = 0; i <= index; ++i) requests[i].sent = true
        if (latest?.value !== sentValue) readback.matched = null
    }
    ReadbackTimer { id: sentReadback }
    // A saved choice can advance while the device repeats its previous reading.
    onSavedValueChanged: if (readback.matched?.value !== savedValue) readback.matched = null
    onConfirmedValueChanged: {
        if (confirmedValue < 0 || !latest) return
        // Read the same snapshot even if the savedValue binding updates later.
        const saved = api.state.savedControls?.[setting]
        // A stable choice makes this reading fresh. Retire the previous match
        // and its skipped steps, keeping any edits made since that report.
        const previous = readback.matched
        if (previous && (saved === undefined || saved === previous.value)) {
            requests = requests.slice(requests.indexOf(previous) + 1)
            if (!latest) return
        }
        // An early match can still precede a rejection or an earlier step's send.
        const matches = confirmedValue === latest.amount && (saved === undefined || saved === latest.value)
        const index = matches && latest.sent ? requests.length - 1 :
            requests.findIndex(request => request.amount === confirmedValue)
        readback.matched = matches && index < requests.length - 1 ? latest : null
        if (index >= 0) requests = requests.slice(index + 1)
        else if (latest.sent || latest === readback.target || saved === latest.value) requests = []
        else expire(requests.length - 1)
    }
    // Delayed reports can still match expired steps, but a rejection cannot restore them.
    function expire(count) {
        for (let i = 0; i < count; ++i) requests[i].expired = true
        if (count === requests.length) requests = []
    }

    // Only a newer accepted edit starts a new window for a rounded device value.
    Timer {
        id: readback
        interval: 4000
        property var target: null
        property var matched: null
        onTriggered: expire(requests.indexOf(target) + 1)
    }
    from: 0
    to: 100
    stepSize: 0
    // Releasing at the original value can otherwise leave the handle at the last touch move.
    snapMode: QQC.Slider.SnapOnRelease
    property int repeatStep: 0
    Keys.onLeftPressed: event => step(-1, event.isAutoRepeat)
    Keys.onRightPressed: event => step(1, event.isAutoRepeat)
    // Qt clears pressed on any key release, even while the pointer still owns the drag.
    Keys.onReleased: event => { if (pressed) event.accepted = true }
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
        if (!visible || !enabled || !api.ready) return
        if (known && amount === targetValue && !api.isDefault(setting)) return
        const request = {amount, value: inverted ? 100 - amount : amount}
        requests = requests.concat([request])
        api.send(setting, request.value, accepted => {
            const index = requests.indexOf(request)
            if (index < 0) return
            if (accepted) {
                if (!request.expired && index > requests.indexOf(readback.target)) {
                    readback.target = request
                    readback.restart()
                }
                return
            }
            const remaining = requests.filter(item => item !== request)
            requests = remaining[remaining.length - 1]?.expired ? [] : remaining
            if (!pressed) restore()
        })
    }

    // SetFor uses the selection at send time. Never carry a drag or a held key across pairs.
    onPairChanged: {
        repeatStep = 0
        requests = []
        if (sentValue >= 0) sentReadback.restart()
        if (pressed) canceled = true
        else restore()
    }
    onPressedChanged: {
        if (pressed) {
            // Detach the binding so a report cannot move the handle under the pointer.
            value = targetValue
            canceled = false
        } else {
            if (modified && !canceled) commit(Math.round(value))
            modified = false
            restore()
            canceled = false
        }
    }
    onMoved: if (pressed) modified = true
    onValueChanged: {
        // AT-SPI writes value directly. Bound reports already match targetValue.
        if (pressed || value === targetValue) return
        if (enabled && visible && pair) commit(Math.round(value))
        restore()
    }
}
