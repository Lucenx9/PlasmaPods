import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    id: picker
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
