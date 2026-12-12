import QtQuick
import org.kde.kirigami as K

Rectangle {
    id: bar
    required property var level
    readonly property color ink: level != null && level < 20 ? K.Theme.neutralTextColor : K.Theme.positiveTextColor
    implicitHeight: 4
    color: Qt.alpha(K.Theme.textColor, 0.13)
    radius: 2
    Rectangle {
        height: parent.height
        width: parent.width * (bar.level ?? 0) / 100
        color: bar.ink
        radius: parent.radius
    }
}
