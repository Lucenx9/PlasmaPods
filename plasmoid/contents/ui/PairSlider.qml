import QtQuick
import QtQuick.Controls as QQC

QQC.Slider {
    required property Bridge api
    required property real reportedValue
    signal edited(int amount)
    readonly property string pair: api.ready ? api.current : ""
    property bool canceled: false
    from: 0
    to: 100
    stepSize: 0
    Keys.onLeftPressed: if (!pressed) edited(Math.max(0, Math.round(value) - 1))
    Keys.onRightPressed: if (!pressed) edited(Math.min(100, Math.round(value) + 1))
    value: reportedValue

    // SetFor uses the selection at send time. Never carry a drag across pairs.
    onPairChanged: if (pressed) canceled = true
    onPressedChanged: {
        if (pressed) {
            canceled = false
        } else if (canceled) {
            value = Qt.binding(() => reportedValue)
        } else if (visible && api.ready) {
            edited(Math.round(value))
        }
    }
    onMoved: if (!pressed) edited(Math.round(value))
}
