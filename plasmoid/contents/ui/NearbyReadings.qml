import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    Layout.fillWidth: true
    visible: !api.ready && readings.count > 0
    spacing: 12
    Repeater {
        id: readings
        model: (root.api.state.pairs ?? []).filter(pair => root.api.state.nearby?.[pair.id])
        ColumnLayout {
            required property var modelData
            readonly property var sample: root.api.state.nearby?.[modelData.id]
            Layout.fillWidth: true
            spacing: 6
            K.Separator { Layout.fillWidth: true }
            QQC.Label {
                visible: root.api.multiple
                Layout.fillWidth: true
                text: root.api.pairName(root.api.state.pairs.findIndex(pair => pair.id === modelData.id))
                textFormat: Text.PlainText
                elide: Text.ElideMiddle
                horizontalAlignment: Text.AlignHCenter
                font.bold: true
            }
            QQC.Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: root.api.translate("Last BLE reading") + " · " +
                      Qt.formatDateTime(new Date(sample?.seenAt ?? 0), "HH:mm:ss")
            }
            NearbyLevels { api: root.api; reading: sample; Layout.fillWidth: true }
        }
    }
}
