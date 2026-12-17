import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

ColumnLayout {
    id: root
    required property Bridge api
    readonly property var device: api.state.device
    spacing: 10
    DeviceDetails {
        api: root.api
        visible: !!root.device?.model
        Layout.fillWidth: true
    }
    K.Separator { Layout.fillWidth: true }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        font.bold: true
        text: root.api.translate("Live diagnostics")
    }
    Repeater {
        model: [
            ["Control channel", root.api.ready],
            ["Model identified", !!root.device?.model],
            ["Battery readings", root.device?.levels?.some(n => n !== null)],
            ["Wear sensor", root.device?.worn != null],
            ["Audio output", root.api.state.volume != null, root.api.state.codec],
            ["Default output", root.api.state.default_output]
        ]
        RowLayout {
            required property var modelData
            Layout.fillWidth: true
            QQC.Label {
                Layout.fillWidth: true
                text: root.api.translate(modelData[0])
                wrapMode: Text.Wrap
            }
            QQC.Label {
                textFormat: Text.PlainText
                text: modelData[1] ? (modelData[2] || root.api.translate("Yes")) : root.api.translate("No")
                color: modelData[1] ? BatteryText.readable(K.Theme.positiveTextColor, K.Theme.backgroundColor, K.Theme.textColor) : K.Theme.textColor
            }
        }
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.translate("For a report without names or serial numbers, run plasmapods-cli diagnostics.")
        opacity: 0.8
    }
    K.Separator { Layout.fillWidth: true }
    ForgetPair {
        api: root.api
        pairId: root.api.current
        pairName: {
            const state = root.api.state
            const index = state.pairs?.findIndex(pair => pair.id === pairId) ?? -1
            const label = root.api.pairName(index, state.name)
            // A device report can match another pair's Bluetooth alias or numbered picker label.
            if (index >= 0 && state.name !== state.pairs[index].name &&
                    state.pairs.some((pair, i) => i !== index && root.api.pairName(i) === label))
                return root.api.pairName(index)
            return label
        }
        visible: root.api.ready && !!pairId
    }
}
