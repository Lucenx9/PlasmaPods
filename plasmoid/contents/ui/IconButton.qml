import QtQuick
import QtQuick.Templates as T
import QtQuick.Controls.impl as Impl
import org.kde.kirigami as K

T.ToolButton {
    id: button
    implicitWidth: 32
    implicitHeight: 32
    hoverEnabled: Qt.styleHints.useHoverEffects
    property int iconSize: 22
    icon.width: iconSize
    icon.height: iconSize
    readonly property color ink: enabled ? K.Theme.textColor : Qt.alpha(Window.contentItem?.K.Theme.textColor ?? K.Theme.textColor, 0.53)
    icon.color: ink
    background: ControlSurface {
        control: button
        down: button.down
        emphasized: button.highlighted
        flat: true
    }
    contentItem: Impl.IconLabel {
        icon: button.icon
        display: T.AbstractButton.IconOnly
        Accessible.ignored: true
    }
}
