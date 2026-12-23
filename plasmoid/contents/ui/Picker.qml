import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    id: picker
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
    delegate: QQC.ItemDelegate {
        id: option
        required property int index
        required property string modelData
        width: ListView.view?.width ?? 0
        // A press held while the popup closes would still activate the option on release.
        enabled: picker.popup.visible && !picker.closing
        highlighted: picker.highlightedIndex === index
        text: modelData
        Accessible.onPressAction: if (picker.popup.opened && picker.enabled) option.clicked()
    }
    // Keep keyboard navigation on the ComboBox even with a KDE Menu popup.
    popup.focus: false
    // Qt can still activate the highlighted row while the popup fades out.
    property bool closing: false
    popup.onAboutToHide: closing = true
    popup.onClosed: closing = false
    popup.onAboutToShow: closing = false
}
