import QtQuick
import org.kde.kirigami as K

SymbolIcon {
    anchors.right: parent.right
    anchors.rightMargin: 10
    anchors.verticalCenter: parent.verticalCenter
    symbol: Qt.resolvedUrl("../images/check.svg")
    size: 16
    color: K.Theme.linkColor
    Accessible.ignored: true
}
