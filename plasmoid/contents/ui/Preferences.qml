import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: settings
    required property Bridge api
    spacing: 5
    property string page: ""
    readonly property var pages: [
        ["Audio", "Audio and playback", "audio-volume-high"],
        ["Profiles", "Listening profiles", "view-media-playlist"],
        ["Hardware", "AirPods controls", "audio-headphones"],
        ["Desktop", "Panel and notifications", "preferences-desktop-notification"],
        ["Nearby", "Proximity and connection", "network-bluetooth"],
        ["History", "Battery history", "office-chart-line"],
        ["Diagnostics", "Device and diagnostics", "help-about"]
    ]
    readonly property string title: api.translate(pages.find(item => item[0] === page)?.[1] ?? "AirPods Settings")
    onVisibleChanged: if (!visible) page = ""
    Connections {
        target: settings.api
        function onCurrentChanged() { settings.page = "" }
    }
    ColumnLayout {
        id: view
        readonly property Bridge api: settings.api
        visible: settings.page === ""
        Layout.fillWidth: true
        spacing: 3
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
        K.Separator { Layout.fillWidth: true }
        Repeater {
            model: settings.pages
            QQC.ItemDelegate {
                id: entry
                required property var modelData
                objectName: "open" + modelData[0]
                activeFocusOnTab: true
                Layout.fillWidth: true
                Layout.minimumHeight: 35
                visible: (modelData[0] !== "Profiles" || settings.api.supports("mode")) &&
                         (modelData[0] !== "Hardware" || settings.api.supports("press")) &&
                         (modelData[0] !== "Nearby" || (settings.api.state.device?.model != null && !settings.api.headphones))
                icon.name: modelData[2]
                text: settings.api.translate(modelData[1])
                rightPadding: 32
                K.Icon {
                    anchors.right: parent.right
                    anchors.rightMargin: 8
                    anchors.verticalCenter: parent.verticalCenter
                    width: 16
                    height: 16
                    source: "go-next-symbolic"
                }
                onClicked: settings.page = modelData[0]
            }
        }
        K.Separator { Layout.fillWidth: true }
        LanguagePicker { api: view.api; Layout.fillWidth: true }
        QQC.Button {
            text: view.api.translate("Disconnect AirPods")
            icon.name: "network-disconnect"
            Layout.fillWidth: true
            onClicked: view.api.send("disconnect",1)
        }
    }
    // Hidden items can retain keyboard focus and act on the newly selected pair.
    Playback { api: settings.api; enabled: visible; visible: settings.page === "Audio"; Layout.fillWidth: true }
    Profiles { api: settings.api; enabled: visible; visible: settings.page === "Profiles"; Layout.fillWidth: true }
    Diagnostics { api: settings.api; enabled: visible; visible: settings.page === "Diagnostics"; Layout.fillWidth: true }
    History { api: settings.api; enabled: visible; visible: settings.page === "History"; Layout.fillWidth: true }
    Hardware { api: settings.api; enabled: visible; visible: settings.page === "Hardware"; Layout.fillWidth: true }
    Desktop { api: settings.api; enabled: visible; visible: settings.page === "Desktop"; Layout.fillWidth: true }
    Nearby { api: settings.api; enabled: visible; visible: settings.page === "Nearby"; Layout.fillWidth: true }
}
