import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

MouseArea {
    required property bool vertical

    implicitWidth: 32
    implicitHeight: implicitWidth
    Layout.fillWidth: vertical
    Layout.fillHeight: !vertical
    Layout.minimumWidth: vertical ? 0 : implicitWidth
    Layout.maximumWidth: vertical ? Infinity : implicitWidth
    Layout.minimumHeight: vertical ? implicitHeight : 0
    Layout.maximumHeight: vertical ? implicitHeight : Infinity

    activeFocusOnTab: true
    Accessible.role: Accessible.Button

    Kirigami.Icon {
        objectName: "coppia"
        anchors.centerIn: parent
        width: Math.min(22, parent.width, parent.height)
        height: width
        isMask: true
        color: Kirigami.Theme.textColor
        source: Qt.resolvedUrl("../images/coppia.svg")
    }
}
