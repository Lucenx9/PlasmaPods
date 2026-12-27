import QtQuick
import QtQuick.Controls as QQC

QQC.Slider {
    required property Bridge api
    required property real targetValue
    property bool known: true
    property bool canReselect: false
    property bool available: true
    readonly property string pair: api.ready && available ? api.current : ""
    property var inputSession: pair
    property bool canceled: false
    property bool modified: false
    signal selected(int amount)
    // Qt's own accessible actions move by stepSize, which is zero here. Use the arrow keys' step.
    Accessible.onIncreaseAction: step(1, false)
    Accessible.onDecreaseAction: step(-1, false)

    from: 0
    to: 100
    stepSize: 0
    // KDE handles the wheel in a separate MouseArea even with wheelEnabled off.
    // Let the surrounding Flickable scroll over the slider.
    wheelEnabled: false
    Component.onCompleted: {
        for (const item of background?.children ?? []) {
            if (item instanceof MouseArea && item.acceptedButtons === Qt.NoButton && !item.hoverEnabled)
                item.enabled = false
        }
    }
    // Releasing at the original value can otherwise leave the handle at the last touch move.
    snapMode: QQC.Slider.SnapOnRelease
    property int repeatStep: 0
    onActiveFocusChanged: repeatStep = 0
    // A held key can repeat faster than the service applies each value and fill its queue.
    property int inFlight: 0
    // Like Qt's own sliders, the handle follows the arrow in right-to-left layouts.
    Keys.onLeftPressed: event => step(mirrored ? 1 : -1, event.isAutoRepeat)
    Keys.onRightPressed: event => step(mirrored ? -1 : 1, event.isAutoRepeat)
    // Qt clears pressed on any key release, even while the pointer still owns the drag.
    Keys.onReleased: event => { if (pressed) event.accepted = true }
    value: targetValue

    function step(delta, repeat) {
        if (pressed || (repeat && (repeatStep !== delta || inFlight > 1))) return
        repeatStep = delta
        const next = Math.max(0, Math.min(100, Math.round(value) + delta))
        if (next !== value) commit(next)
    }

    function restore() {
        value = Qt.binding(() => targetValue)
    }
    function commit(amount) {
        if (!visible || !enabled || !api.ready) return
        if (known && amount === targetValue && !canReselect) return
        selected(amount)
    }

    // A held key or drag belongs to the pair and service that started it.
    onInputSessionChanged: {
        repeatStep = 0
        if (pressed) canceled = true
        else restore()
    }
    onPressedChanged: {
        if (pressed) {
            // Detach the binding so a Reading cannot move the handle under the pointer.
            value = targetValue
            canceled = false
        } else {
            if (modified && !canceled) commit(Math.round(value))
            modified = false
            restore()
            canceled = false
        }
    }
    // A click on the handle can move it by a fraction of a step.
    onMoved: if (pressed && Math.round(valueAt(position)) !== targetValue) modified = true
    onValueChanged: {
        // AT-SPI writes value directly. Bound Readings already match targetValue.
        if (pressed || value === targetValue) return
        // Ignore fractional changes that round to the same percentage.
        const amount = Math.round(value)
        if (amount !== targetValue && enabled && visible && pair) commit(amount)
        restore()
    }
}
