import QtQuick.Controls as QQC

QQC.ComboBox {
    // Keep keyboard navigation on the ComboBox even with a KDE Menu popup.
    popup.focus: false
    // Qt can still activate the highlighted row while the popup fades out.
    property bool closing: false
    popup.onAboutToHide: closing = true
    popup.onClosed: closing = false
    popup.onAboutToShow: closing = false
}
