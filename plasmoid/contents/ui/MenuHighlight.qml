import QtQuick
import QtQuick.Templates as T
import org.kde.kirigami as K

Rectangle {
    id: row
    required property T.AbstractButton item
    required property bool highlighted
    implicitHeight: 34
    // Breeze also paints a moving ListView highlight behind the delegate.
    K.Theme.inherit: false
    K.Theme.colorSet: K.Theme.Button
    color: K.Theme.backgroundColor
    Rectangle {
        anchors.fill: parent
        radius: 6
        color: Qt.alpha(K.Theme.highlightColor, row.item.down ? 0.3 : row.highlighted ? 0.19 : 0)
        border.width: row.highlighted ? 1 : 0
        border.color: Qt.alpha(K.Theme.highlightColor, 0.6)
    }
}
