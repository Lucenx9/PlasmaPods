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
    from: 0
    to: 100
    stepSize: 0
    Keys.onLeftPressed: if (!pressed) commit(Math.max(0, Math.round(value) - 1))
    Keys.onRightPressed: if (!pressed) commit(Math.min(100, Math.round(value) + 1))
    value: reportedValue

    function restore() {
        value = Qt.binding(() => reportedValue)
    }
    function commit(amount) {
        modified = false
        if (canceled || !visible || !api.ready || (known && amount === reportedValue)) {
            restore()
            return
        }
        const version = ++revision
        api.send(setting, inverted ? 100 - amount : amount, accepted => {
            if (!accepted && version === revision && !pressed) restore()
        })
    }

    // SetFor uses the selection at send time. Never carry a drag across pairs.
    onPairChanged: if (pressed) canceled = true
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
