import QtQuick
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

QQC.CheckBox {
    id: option
    required property Bridge api
    required property bool selected
    checked: selected
    PairPressGuard { api: option.api; button: option; target: String(option.selected) }
    // Qt's default accessible toggle changes checked without updating the draft.
    Accessible.onToggleAction: if (option.visible && option.enabled) option.clicked()
    padding: 6
    spacing: 8
    implicitHeight: Math.max(32, Math.max(implicitIndicatorHeight, implicitContentHeight) + topPadding + bottomPadding)
    background: ControlSurface {
        id: surface
        control: option
        down: option.down
        flat: true
    }
    indicator: Rectangle {
        implicitWidth: Math.max(18, option.font.pixelSize)
        implicitHeight: implicitWidth
        x: option.mirrored ? option.width - width - option.rightPadding : option.leftPadding
        y: Math.round((option.height - height) / 2)
        radius: 5
        color: option.checked ? surface.accent : K.Theme.backgroundColor
        border.width: option.checked ? 0 : 1
        border.color: Qt.alpha(K.Theme.textColor, option.hovered ? 0.8 : 0.55)
        SymbolIcon {
            visible: option.checked
            anchors.centerIn: parent
            size: parent.width - 2
            color: BatteryText.luminance(parent.color) > 0.18 ? "black" : "white"
            symbol: Qt.resolvedUrl("../images/check.svg")
            Accessible.ignored: true
        }
    }
    contentItem: QQC.Label {
        leftPadding: option.mirrored ? 0 : option.implicitIndicatorWidth + option.spacing
        rightPadding: option.mirrored ? option.implicitIndicatorWidth + option.spacing : 0
        text: option.K.MnemonicData.active ? option.K.MnemonicData.richTextLabel : option.text
        font: option.font
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.Wrap
        Accessible.ignored: true
    }
}
