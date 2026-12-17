import QtQuick
import QtQuick.Controls as QQC

QQC.MenuItem {
    id: entry
    // Qt 6.8 needs a press handler. A pair change can close the menu before activation.
    Accessible.onPressAction: if (entry.menu?.opened && entry.visible && entry.enabled) entry.clicked()
}
