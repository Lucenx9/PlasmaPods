import QtQuick
import QtQuick.Controls as QQC
import org.kde.kirigami as K

QQC.Slider {
    id: slider
    required property Bridge api
    required property real targetValue
    property bool known: true
    property bool canReselect: false
    property bool available: true
    readonly property string pair: api.ready && available ? api.current : ""
    property var inputSession: pair
    property bool canceled: false
    property int pressValue: 0
    property bool modified: false
    signal selected(int amount)
    // Qt's own accessible actions move by stepSize, which is zero here. Use the arrow keys' step.
    Accessible.onIncreaseAction: step(1, false)
    Accessible.onDecreaseAction: step(-1, false)

    from: 0
    to: 100
    stepSize: 0
    // Let the surrounding Flickable scroll over the slider.
    wheelEnabled: false
    padding: 4
    implicitHeight: 24
    background: Rectangle {
        K.Theme.inherit: false
        K.Theme.colorSet: K.Theme.Button
        implicitWidth: 100
        x: slider.leftPadding + slider.handle.width / 2
        y: Math.round((slider.height - height) / 2)
        width: Math.max(0, slider.availableWidth - slider.handle.width)
        height: 4
        radius: 2
        color: Qt.alpha(slider.K.Theme.textColor, 0.2)
        Rectangle {
            x: slider.mirrored ? parent.width - width : 0
            width: parent.width * slider.position
            height: parent.height
            radius: parent.radius
            color: K.Theme.highlightColor
        }
    }
    handle: Rectangle {
        x: slider.leftPadding + slider.visualPosition * (slider.availableWidth - width)
        y: Math.round((slider.height - height) / 2)
        implicitWidth: 16
        implicitHeight: 16
        radius: 8
        color: slider.K.Theme.textColor
        Rectangle {
            anchors.fill: parent
            anchors.margins: -4
            radius: width / 2
            color: "transparent"
            border.width: 2
            border.color: Qt.alpha(parent.color, slider.visualFocus ? 1 : slider.pressed ? 0.5 : slider.hovered ? 0.25 : 0)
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
        const next = Math.max(from, Math.min(to, Math.round(value) + delta))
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
            pressValue = Math.round(value)
            canceled = false
        } else {
            if (modified && !canceled) commit(Math.round(value))
            modified = false
            restore()
            canceled = false
        }
    }
    // A Reading can change the target while a click moves the handle by a fraction of a step.
    onMoved: if (pressed && Math.round(valueAt(position)) !== pressValue) modified = true
    onValueChanged: {
        // AT-SPI writes value directly. Bound Readings already match targetValue.
        if (pressed || value === targetValue) return
        // Ignore fractional changes that round to the same percentage.
        const amount = Math.round(value)
        if (amount !== targetValue && enabled && visible && pair) commit(amount)
        restore()
    }
}
