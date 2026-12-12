import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

RowLayout {
    id: row
    required property Bridge api
    required property var reading
    spacing: 16
    Repeater {
        model: [row.api.translate("Left"), row.api.translate("Right"), row.api.translate("Case")]
        ColumnLayout {
            id: slot
            required property int index
            required property string modelData
            readonly property var level: row.reading?.levels[index] ?? null
            Layout.fillWidth: true
            Layout.preferredWidth: 84
            spacing: 4
            QQC.Label {
                Layout.alignment: Qt.AlignHCenter
                text: slot.modelData
                font.pixelSize: 12
                opacity: 0.8
            }
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: 2
                QQC.Label {
                    objectName: "bleLevel" + slot.index
                    text: slot.level === null ? "—" : slot.level + "%"
                    font.bold: true
                    font.pixelSize: 16
                }
                K.Icon {
                    visible: row.reading?.charging[slot.index] ?? false
                    source: Qt.resolvedUrl("../images/bolt.svg")
                    isMask: true
                    color: bar.ink
                    implicitWidth: 16
                    implicitHeight: 16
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
