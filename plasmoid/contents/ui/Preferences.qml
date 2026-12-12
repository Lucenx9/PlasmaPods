import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 6
    RowLayout {
        Layout.fillWidth: true
        spacing: 14
        Row {
            spacing: 4
            Repeater {
                model: 2
                Image {
                    required property int index
                    source: "../images/bud.svg"
                    width: 52
                    height: 74
                    fillMode: Image.PreserveAspectFit
                    mirror: index === 1
                }
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            QQC.Label {
                Layout.fillWidth: true
                text: view.api.state.name ?? ""
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font.bold: true
            }
            Repeater {
                model: 3
                Charge {
                    api: view.api
                    required property int index
                    slot: index
                    device: view.api.state.device
                    compact: true
                    Layout.fillWidth: true
                }
            }
        }
    }
    K.Separator { Layout.fillWidth: true }
    Repeater {
        model: [
            ["one",view.api.translate("Noise Cancellation with One AirPod"),"audio-headphones"],
            ["allowOff",view.api.translate("Allow Off Mode"),"audio-volume-muted"],
            ["personal",view.api.translate("Personalized Volume"),"audio-volume-high"],
            ["popup",view.api.translate("Connection Notification"),"preferences-desktop-notification"]
        ]
        Toggle {
            api: view.api
            required property var modelData
            text: view.api.label(modelData[0], modelData[1])
            known: modelData[0] === "popup" || view.api.settings[modelData[0]] !== undefined
            symbol: modelData[2]
            enabledValue: modelData[0] === "popup" ? (view.api.state.popup ?? false) : view.api.settings[modelData[0]] === 1
            onChange: v => view.api.send(modelData[0],Number(v))
        }
    }
    K.Separator { Layout.fillWidth: true }
    Repeater {
        model: [
            ["microphone",view.api.translate("Microphone"),[view.api.translate("Automatic"),view.api.translate("Right"),view.api.translate("Left")]],
            ["hold",view.api.translate("Press and Hold"),["Standard",view.api.translate("Short"),view.api.translate("Shorter")]]
        ]
        RowLayout {
            id: row
            required property var modelData
            QQC.Label { text: view.api.label(row.modelData[0], row.modelData[1]); Layout.fillWidth: true }
            QQC.ComboBox {
                model: row.modelData[2]
                Accessible.name: row.modelData[1]
                currentIndex: view.api.settings[row.modelData[0]] ?? -1
                displayText: currentIndex < 0 ? "—" : currentText
                onActivated: i => view.api.send(row.modelData[0],i)
            }
        }
    }
    LanguagePicker { api: view.api; Layout.fillWidth: true }
    QQC.Button {
        text: view.api.translate("Disconnect AirPods")
        icon.name: "network-disconnect"
        Layout.fillWidth: true
        onClicked: view.api.send("disconnect",1)
    }
}
