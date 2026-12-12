import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 5
    RowLayout {
        Layout.fillWidth: true
        spacing: 14
        Row {
            spacing: 4
            Repeater {
                model: view.api.headphones ? 1 : 2
                Image {
                    required property int index
                    objectName: "settingsArt" + index
                    source: view.api.earpiece
                    width: view.api.headphones ? 90 : 52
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
            QQC.Label {
                Layout.fillWidth: true
                readonly property var profile: view.api.state.device?.model
                text: profile ? profile.name + " · " + profile.number : view.api.translate("Unknown model")
                elide: Text.ElideRight
                opacity: 0.8
            }
            Repeater {
                model: view.api.batteryCount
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
    DeviceDetails {
        api: view.api
        visible: !!view.api.state.device?.model
        Layout.fillWidth: true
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
            objectName: modelData[0]
            visible: modelData[0] === "popup" || view.api.supports(modelData[0])
            text: view.api.label(modelData[0], modelData[1])
            known: modelData[0] === "popup" || view.api.settings[modelData[0]] !== undefined
            symbol: modelData[2]
            enabledValue: modelData[0] === "popup" ? (view.api.state.popup ?? false) : view.api.settings[modelData[0]] === 1
            onChange: v => view.api.send(modelData[0],Number(v))
        }
    }
    K.Separator { Layout.fillWidth: true; visible: view.api.supports("microphone") || view.api.supports("hold") }
    Repeater {
        model: [
            ["microphone",view.api.translate("Microphone"),[view.api.translate("Automatic"),view.api.translate("Right"),view.api.translate("Left")]],
            ["hold",view.api.translate("Press and Hold"),["Standard",view.api.translate("Short"),view.api.translate("Shorter")]]
        ]
        RowLayout {
            id: row
            objectName: modelData[0]
            visible: view.api.supports(modelData[0])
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
    K.Separator { Layout.fillWidth: true }
    Toggle {
        api: view.api
        objectName: "resume"
        visible: view.api.state.pause ?? false
        symbol: "media-playback-start"
        text: view.api.translate("Resume when worn again")
        enabledValue: view.api.state.resume ?? false
        onChange: v => view.api.send("resume", Number(v))
    }
    Toggle {
        api: view.api
        objectName: "stem"
        visible: view.api.supports("stem")
        symbol: "media-skip-forward"
        text: view.api.translate("Double press for next, triple for previous")
        enabledValue: view.api.state.device?.stem ?? false
        onChange: v => view.api.send("stem", Number(v))
    }
    RowLayout {
        visible: view.api.supports("conversation")
        QQC.Label {
            id: limitTitle
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: view.api.translate("Volume during conversations")
        }
        QQC.ComboBox {
            objectName: "duck"
            Accessible.name: limitTitle.text
            readonly property var limits: [0,15,25,40,60]
            model: [view.api.translate("Unchanged"),"15%","25%","40%","60%"]
            currentIndex: limits.indexOf(view.api.state.duck ?? 0)
            displayText: currentIndex < 0 ? view.api.state.duck + "%" : currentText
            onActivated: i => view.api.send("duck", limits[i])
        }
    }
    Toggle {
        api: view.api
        objectName: "indicator"
        symbol: "battery"
        text: view.api.translate("Show battery percentage in panel")
        enabledValue: view.api.state.indicator ?? false
        onChange: v => view.api.send("indicator", Number(v))
    }
    LanguagePicker { api: view.api; Layout.fillWidth: true }
    QQC.Button {
        text: view.api.translate("Disconnect AirPods")
        icon.name: "network-disconnect"
        Layout.fillWidth: true
        onClicked: view.api.send("disconnect",1)
    }
}
