import QtQuick
import org.kde.kirigami as K

K.ShadowedRectangle {
    radius: 10
    K.Theme.inherit: false
    K.Theme.colorSet: K.Theme.Button
    color: K.Theme.backgroundColor
    border.width: 1
    border.color: Qt.alpha(K.Theme.textColor, 0.2)
    shadow.yOffset: 3
    shadow.size: 12
    shadow.color: Qt.rgba(0, 0, 0, 0.24)
}
