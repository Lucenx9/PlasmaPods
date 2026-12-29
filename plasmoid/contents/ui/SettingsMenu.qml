import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Templates as T
import org.kde.kirigami as K

QQC.Menu {
    required property T.AbstractButton trigger
    property bool above: false
    property int returnReason: Qt.PopupFocusReason
    property bool returnFocus: true

    x: trigger.width - width
    y: above ? -height - margins : trigger.height + margins
    margins: K.Units.smallSpacing
    horizontalPadding: 4
    verticalPadding: 4
    // Fusion needs a non-empty viewport before the list can measure its rows.
    background: MenuSurface { implicitWidth: 164; implicitHeight: 42 }
    onAboutToShow: contentItem.enabled = true
    onAboutToHide: contentItem.enabled = false

    function showMenu() {
        returnReason = trigger.focusReason
        // Qt only knows the full height after opening. Choose the roomier side.
        above = trigger.mapToItem(null, 0, trigger.height / 2).y > trigger.Window.window.height / 2
        open()
    }
    function restoreFocus() {
        if (!trigger.visible) return
        trigger.forceActiveFocus(returnReason)
        // The popup may already have restored focus with a non-keyboard reason.
        trigger.focusReason = returnReason
    }
    onClosed: if (returnFocus) restoreFocus()
}
