import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    // Plasma's style changes the choice on scroll. Let the page scroll instead.
    wheelEnabled: false
    // Pickers name their setting, which hides the choice from screen readers.
    Accessible.description: displayText
    // Keep keyboard navigation on the ComboBox even with a KDE Menu popup.
    popup.focus: false
    // Qt can still activate the highlighted row while the popup fades out.
    property bool closing: false
    popup.onAboutToHide: closing = true
    popup.onClosed: closing = false
    popup.onAboutToShow: closing = false
}
