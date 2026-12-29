import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Controls.impl as Impl
import org.kde.kirigami as K

QQC.MenuItem {
    id: entry
    K.Theme.inherit: false
    K.Theme.colorSet: K.Theme.Button
    height: implicitHeight
    icon.width: 16
    icon.height: 16
    readonly property color ink: enabled ? K.Theme.textColor : Qt.alpha(Window.contentItem?.K.Theme.textColor ?? K.Theme.textColor, 0.53)
    icon.color: ink
    leftPadding: 10
    rightPadding: checkable ? 32 : 10
    verticalPadding: 6
    background: MenuHighlight { item: entry; highlighted: entry.highlighted }
    indicator: SelectionMark { visible: entry.checkable && entry.checked }
    contentItem: Impl.IconLabel {
        alignment: Qt.AlignLeft | Qt.AlignVCenter
        spacing: 8
        text: entry.K.MnemonicData.active ? entry.K.MnemonicData.richTextLabel : entry.text
        icon: entry.icon
        font: entry.font
        color: entry.ink
    }
    // Qt 6.8 needs a press handler. A pair change can close the menu before activation.
    Accessible.onPressAction: if (entry.menu?.opened && entry.visible && entry.enabled) entry.clicked()
}
