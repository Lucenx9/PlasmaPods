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
        ["Desktop", "Panel and notifications", "notifications-symbolic"],
        ["Nearby", "Proximity and connection", "network-bluetooth"],
        ["History", "Battery history", "office-chart-line"],
        ["Diagnostics", "Device and diagnostics", "help-about"],
        ["Updates", "About and updates", "system-software-update"]
    ]
    readonly property string title: api.translate(pages.find(item => item[0] === page)?.[1] ?? "AirPods Settings")
    onVisibleChanged: if (!visible) page = ""
    Connections {
        target: settings.api
        function onCurrentChanged() { if (settings.page !== "Updates") settings.page = "" }
    }
    ColumnLayout {
        id: view
        readonly property Bridge api: settings.api
        visible: settings.page === ""
        enabled: visible
        Layout.fillWidth: true
        spacing: 1
        RowLayout {
            Layout.bottomMargin: 7
            Layout.fillWidth: true
            spacing: 12
            Row {
                spacing: 4
                Repeater {
                    model: view.api.headphones ? 1 : 2
                    Image {
                        required property int index
                        objectName: "settingsArt" + index
                        source: view.api.earpiece
                        width: view.api.headphones ? 86 : Math.min(50, Math.floor(view.width / 7))
                        height: 74
                        fillMode: Image.PreserveAspectFit
                        mirror: index === 1
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                QQC.Label {
                    Layout.fillWidth: true
                    text: view.api.state.name ?? ""
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                    font.bold: true
                    font.pointSize: K.Theme.defaultFont.pointSize * 1.12
                }
                QQC.Label {
                    Layout.fillWidth: true
                    readonly property var profile: view.api.state.device?.model
                    text: !profile ? view.api.translate("Unknown model") :
                        profile.name === view.api.state.name ? profile.number : profile.name + " · " + profile.number
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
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
                // The default list item role exposes only focus to AT-SPI.
                Accessible.role: Accessible.Button
                Accessible.onPressAction: if (entry.visible && entry.enabled) entry.clicked()
                activeFocusOnTab: true
                Layout.fillWidth: true
                Layout.minimumHeight: 40
                implicitHeight: Math.max(40, implicitContentHeight + topPadding + bottomPadding)
                leftPadding: 8
                rightPadding: 8
                topPadding: 5
                bottomPadding: 5
                visible: (modelData[0] !== "Profiles" || settings.api.supports("mode")) &&
                         (modelData[0] !== "Hardware" || settings.api.supports("press")) &&
                         (modelData[0] !== "Nearby" || (settings.api.state.device?.model != null && !settings.api.headphones))
                icon.name: modelData[2]
                text: settings.api.translate(modelData[1])
                background: Rectangle {
                    radius: 5
                    color: Qt.alpha(K.Theme.highlightColor, entry.down ? 0.28 : entry.hovered ? 0.13 : 0)
                    border.width: entry.visualFocus ? 2 : 0
                    border.color: Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
                }
                contentItem: RowLayout {
                    spacing: 10
                    K.Icon {
                        source: entry.icon.name
                        implicitWidth: 22
                        implicitHeight: 22
                        Accessible.ignored: true
                    }
                    QQC.Label {
                        Layout.fillWidth: true
                        text: entry.text
                        wrapMode: Text.Wrap
                    }
                    K.Icon {
                        source: "go-next-symbolic"
                        implicitWidth: 16
                        implicitHeight: 16
                        Accessible.ignored: true
                    }
                }
                onClicked: settings.page = modelData[0]
            }
        }
        K.Separator { Layout.fillWidth: true }
        LanguagePicker {
            api: view.api
            Layout.fillWidth: true
            Layout.topMargin: 5
            Layout.bottomMargin: 5
        }
        QQC.Button {
            id: disconnectButton
            Layout.minimumHeight: 30
            objectName: "disconnectPair"
            PairPressGuard { api: view.api; button: disconnectButton }
            text: view.api.translate("Disconnect AirPods")
            icon.name: "network-disconnect"
            Layout.fillWidth: true
            onClicked: view.api.send("disconnect",1)
        }
    }
    QQC.Label {
        visible: !!settings.api.state.pending && (settings.page === "Audio" || settings.page === "Profiles")
        Layout.fillWidth: true
        text: settings.api.translate("Waiting for AirPods…")
        wrapMode: Text.Wrap
    }
    // Hidden items can retain keyboard focus and act on the newly selected pair.
    Playback { api: settings.api; enabled: visible; visible: settings.page === "Audio"; Layout.fillWidth: true }
    Profiles { api: settings.api; enabled: visible; visible: settings.page === "Profiles"; Layout.fillWidth: true }
    Diagnostics { api: settings.api; enabled: visible; visible: settings.page === "Diagnostics"; Layout.fillWidth: true }
    Updates { api: settings.api; enabled: visible; visible: settings.page === "Updates"; Layout.fillWidth: true }
    History { api: settings.api; enabled: visible; visible: settings.page === "History"; Layout.fillWidth: true }
    Hardware { api: settings.api; enabled: visible; visible: settings.page === "Hardware"; Layout.fillWidth: true }
    Desktop { api: settings.api; enabled: visible; visible: settings.page === "Desktop"; Layout.fillWidth: true }
    Nearby { api: settings.api; enabled: visible; visible: settings.page === "Nearby"; Layout.fillWidth: true }
}
