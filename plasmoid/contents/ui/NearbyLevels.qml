import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

RowLayout {
    id: row
    required property Bridge api
    required property var reading
    property bool single: false
    spacing: 16
    Repeater {
        model: row.single ? [row.api.translate("Headphones")] : [row.api.translate("Left"), row.api.translate("Right"), row.api.translate("Case")]
        ColumnLayout {
            id: slot
            required property int index
            required property string modelData
            readonly property var level: row.reading?.levels?.[index] ?? null
            Layout.fillWidth: true
            Layout.preferredWidth: 84
            spacing: 4
            QQC.Label {
                Layout.alignment: Qt.AlignHCenter
                text: slot.modelData
                font.pixelSize: 12
                opacity: 0.8
            }
            Item {
                Layout.fillWidth: true
                implicitHeight: percentage.implicitHeight
                QQC.Label {
                    id: percentage
                    objectName: "bleLevel" + slot.index
                    anchors.centerIn: parent
                    text: slot.level === null ? "—" : slot.level + "%"
                    font.bold: true
                    font.pixelSize: 16
                }
                SymbolIcon {
                    anchors.left: percentage.right
                    anchors.leftMargin: 2
                    anchors.verticalCenter: percentage.verticalCenter
                    visible: slot.level !== null && !!row.reading?.charging?.[slot.index]
                    symbol: Qt.resolvedUrl("../images/bolt.svg")
                    size: 16
                    color: BatteryText.readable(bar.ink, K.Theme.backgroundColor, K.Theme.textColor)
                    Accessible.name: row.api.translate("Charging")
                }
            }
            LevelBar {
                id: bar
                Layout.fillWidth: true
                level: slot.level
            }
        }
    }
}
