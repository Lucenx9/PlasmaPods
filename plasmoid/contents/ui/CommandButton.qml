import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Controls.impl as Impl
import org.kde.kirigami as K

// A press held while the pair or the service changes must not act on the new one.
// Set `target` too if the action can change while `pickerSession` stays the same.
QQC.Button {
    id: command
    K.Theme.inherit: false
    K.Theme.colorSet: K.Theme.Button
    required property Bridge api
    property alias target: guard.target
    property alias session: guard.session
    PairPressGuard { id: guard; api: command.api; button: command }
    implicitWidth: Math.max(72, Math.ceil(implicitContentWidth) + leftPadding + rightPadding)
    implicitHeight: Math.max(34, implicitContentHeight + topPadding + bottomPadding)
    leftPadding: 12
    rightPadding: 12
    verticalPadding: 6
    spacing: 6
    icon.width: 16
    icon.height: 16
    readonly property color ink: enabled ? K.Theme.textColor : Qt.alpha(Window.contentItem?.K.Theme.textColor ?? K.Theme.textColor, 0.53)
    readonly property string caption: K.MnemonicData.active ? K.MnemonicData.richTextLabel.replace(/\n/g, "<br>") : text
    icon.color: ink
    background: ControlSurface {
        control: command
        down: command.down
        flat: command.flat
        emphasized: command.highlighted
    }
    contentItem: Impl.IconLabel {
        icon: command.icon
        text: command.caption
        font: command.font
        color: command.ink
        spacing: command.spacing
        mirrored: command.mirrored
        display: command.display
    }
}
