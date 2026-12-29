import QtQuick
import QtQuick.Controls as QQC
import org.kde.kirigami as K

QQC.Label {
    id: label
    K.Theme.inherit: false
    K.Theme.colorSet: K.Theme.Button
    required property bool expanded
    textFormat: Text.PlainText
    elide: Text.ElideMiddle
    verticalAlignment: Text.AlignVCenter
    rightPadding: 28
    color: enabled ? K.Theme.textColor : Qt.alpha(Window.contentItem?.K.Theme.textColor ?? K.Theme.textColor, 0.53)
    Accessible.ignored: true
    SymbolIcon {
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        symbol: Qt.resolvedUrl("../images/chevron.svg")
        size: 16
        color: label.color
        opacity: label.expanded ? 1 : 0.72
        rotation: label.expanded ? 180 : 0
        Accessible.ignored: true
    }
}
