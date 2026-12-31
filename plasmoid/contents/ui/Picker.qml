pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    id: field
    required property var inputSession
    readonly property var heldKeys: new Set()
    function isRepeat(event) { return event.isAutoRepeat }
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) return
        if (!isRepeat(event)) heldKeys.add(event.key)
        else if (!heldKeys.has(event.key)) event.accepted = true
    }
    // Qt can accept a release on a reopened popup while a different key is pressed.
    Keys.onReleased: event => {
        if (isRepeat(event) || heldKeys.delete(event.key)) return
        if ([Qt.Key_Space, Qt.Key_Select, Qt.Key_Return, Qt.Key_Enter].includes(event.key)) event.accepted = true
    }
    onActiveFocusChanged: heldKeys.clear()
    onInputSessionChanged: {
        heldKeys.clear()
        if (popup?.visible) popup.close()
        // Qt clears its read-only pressed state on focus loss. Keep the keyboard here.
        if (pressed && activeFocus) {
            const reason = focusReason
            focus = false
            forceActiveFocus(reason)
        }
    }
    // Plasma's style changes the choice on scroll. Let the page scroll instead.
    wheelEnabled: false
    // Pickers name their setting, which hides the choice from screen readers.
    Accessible.description: displayText
    // Qt Quick gives combo boxes and their options no press action.
    Accessible.onPressAction: {
        if (!visible || !enabled || popup.visible) return
        forceActiveFocus()
        popup.open()
    }
    // Keep the style's text field and background for Qt's width measurements and KDE's
    // cursor handling. The desktop style otherwise paints the value inside the background.
    background.visible: false
    contentItem.visible: false
    indicator: null
    leftPadding: flat ? 6 : 12
    rightPadding: 36
    implicitHeight: Math.max(flat ? 40 : 34, valueLabel.implicitHeight + 12)
    implicitWidth: Math.max(164, implicitContentWidth + 52)
    ControlSurface {
        anchors.fill: parent
        control: field
        down: field.down
        flat: field.flat
    }
    readonly property alias title: valueLabel
    PickerLabel {
        id: valueLabel
        anchors.fill: parent
        anchors.leftMargin: field.leftPadding
        // Keep the arrow beside a flat title without shrinking the button or its menu.
        anchors.rightMargin: field.flat ? Math.max(8, field.width - field.leftPadding - Math.ceil(implicitWidth)) : 8
        text: field.displayText
        expanded: field.popup.visible
        font: field.font
    }
    delegate: PickerOption {
        required property string modelData
        picker: field
        closing: field.closing
        text: modelData
    }
    popup.background: MenuSurface {}
    popup.padding: 4
    popup.y: height + 4
    popup.height: Math.min(popup.contentItem.implicitHeight + popup.topPadding + popup.bottomPadding,
                           Window.height - popup.topMargin - popup.bottomMargin)
    // Keep keyboard navigation on the ComboBox even with a KDE Menu popup.
    popup.focus: false
    // Qt can still activate the highlighted row while the popup fades out.
    property bool closing: false
    popup.onAboutToHide: closing = true
    popup.onClosed: closing = false
    popup.onAboutToShow: closing = false
}
