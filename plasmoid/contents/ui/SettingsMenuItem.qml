import QtQuick
import QtQuick.Controls as QQC

QQC.MenuItem {
    id: entry
    // Qt exposes only focus for menu items without an explicit press action.
    Accessible.onPressAction: if (entry.menu?.opened && entry.visible && entry.enabled) entry.clicked()
}
