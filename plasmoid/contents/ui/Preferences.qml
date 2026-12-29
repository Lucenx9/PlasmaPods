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
        ["Audio", "Audio and playback", "volume"],
        ["Profiles", "Listening profiles", "playlist"],
        ["Hardware", "AirPods controls", "headphones"],
        ["Desktop", "Panel and notifications", "bell"],
        ["Nearby", "Proximity and connection", "bluetooth"],
        ["History", "Battery history", "chart"],
        ["Diagnostics", "Device and diagnostics", "info"],
        ["Updates", "About and updates", "update"]
    ]
    // Setup reuses the pages below, so a choice stays on screen if the same switch is opened there.
    readonly property bool setup: page === "Setup"
    readonly property string title: api.translate(setup ? "Set up PlasmaPods"
        : pages.find(item => item[0] === page)?.[1] ?? "AirPods Settings")
    signal setupFinished()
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
            Layout.fillWidth: true
            Layout.bottomMargin: 2
            spacing: 8
            Row {
                spacing: 1
                Repeater {
                    model: view.api.headphones ? 1 : 2
                    Image {
                        required property int index
                        objectName: "settingsArt" + index
                        source: view.api.earpiece
                        width: view.api.headphones ? 26 : 17
                        height: 23
                        sourceSize: Qt.size(width * 2, height * 2)
                        fillMode: Image.PreserveAspectFit
                        mirror: index === 1
                    }
                }
            }
            GridLayout {
                Layout.fillWidth: true
                columns: pair.implicitWidth + modelLabel.implicitWidth + columnSpacing <= width ? 2 : 1
                rowSpacing: 0
                QQC.Label {
                    id: pair
                    Layout.fillWidth: true
                    text: view.api.currentPairName
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    font.bold: true
                    font.pointSize: K.Theme.defaultFont.pointSize * 1.12
                }
                QQC.Label {
                    id: modelLabel
                    Layout.fillWidth: parent.columns === 1
                    readonly property var profile: view.api.state.device?.model
                    text: !profile ? view.api.translate("Unknown model") :
                        profile.name === view.api.state.name ? profile.number : profile.name + " · " + profile.number
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    opacity: 0.8
                }
            }
        }
        GridLayout {
            Layout.fillWidth: true
            Layout.bottomMargin: 4
            visible: view.api.batteryCount > 0
            // Give each reading a full row when larger type would split the labels.
            columns: width < modelLabel.font.pixelSize * 20 ? 1 : 3
            columnSpacing: 12
            Repeater {
                model: view.api.batteryCount
                Charge {
                    api: view.api
                    required property int index
                    slot: index
                    device: view.api.state.device
                    compact: true
                    Layout.fillWidth: true
                    Layout.preferredWidth: 96
                    Layout.alignment: Qt.AlignTop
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
                leftPadding: 6
                rightPadding: 6
                topPadding: 5
                bottomPadding: 5
                visible: (modelData[0] !== "Profiles" || settings.api.supports("mode")) &&
                         (modelData[0] !== "Hardware" || settings.api.supports("press")) &&
                         (modelData[0] !== "Nearby" || (settings.api.state.device?.model != null && !settings.api.headphones))
                enabled: visible
                text: settings.api.translate(modelData[1])
                background: Rectangle {
                    radius: 5
                    color: Qt.alpha(K.Theme.highlightColor, entry.down ? 0.28 : entry.hovered ? 0.13 : 0)
                    border.width: entry.visualFocus ? 2 : 0
                    border.color: Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
                }
                contentItem: RowLayout {
                    spacing: 10
                    SymbolIcon {
                        symbol: Qt.resolvedUrl("../images/" + entry.modelData[2] + ".svg")
                        size: 22
                        color: K.Theme.textColor
                        Accessible.ignored: true
                    }
                    QQC.Label {
                        Layout.fillWidth: true
                        text: entry.text
                        wrapMode: Text.Wrap
                    }
                    SymbolIcon {
                        symbol: Qt.resolvedUrl("../images/chevron.svg")
                        size: 16
                        color: K.Theme.textColor
                        opacity: 0.72
                        rotation: entry.mirrored ? 90 : -90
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
        CommandButton {
            Layout.minimumHeight: 30
            objectName: "disconnectPair"
            api: view.api
            text: view.api.translate("Disconnect AirPods")
            icon.name: "network-disconnect"
            Layout.fillWidth: true
            onClicked: view.api.send("disconnect",1)
        }
    }
    QQC.Label {
        visible: settings.api.modePending && (settings.page === "Audio" || settings.page === "Profiles")
        Layout.fillWidth: true
        text: settings.api.translate("Waiting for AirPods…")
        wrapMode: Text.Wrap
    }
    // Keep visited pages alive for pending replies. A Loader adds a focus scope
    // that breaks focus restoration after closing the Forget pair dialog.
    component DeferredPage: Repeater {
        required property bool selected
        property bool needed: selected
        model: 0
        onNeededChanged: if (needed) model = 1
    }

    // Hidden items can retain keyboard focus and act on the newly selected pair.
    Playback { api: settings.api; enabled: visible; visible: settings.page === "Audio"; Layout.fillWidth: true }
    DeferredPage {
        id: profiles
        selected: settings.page === "Profiles"
        Profiles { api: settings.api; enabled: visible; visible: profiles.selected; Layout.fillWidth: true }
    }
    DeferredPage {
        id: diagnostics
        selected: settings.page === "Diagnostics"
        Diagnostics { api: settings.api; enabled: visible; visible: diagnostics.selected; Layout.fillWidth: true }
    }
    Updates { api: settings.api; enabled: visible; visible: settings.page === "Updates"; Layout.fillWidth: true }
    History { api: settings.api; enabled: visible; visible: settings.page === "History"; Layout.fillWidth: true }
    DeferredPage {
        id: hardware
        selected: settings.page === "Hardware"
        // Older services rely on the controls to start the confirmation timers.
        needed: selected || (!!settings.api.sent && Object.keys(settings.api.sent).length > 0)
        Hardware { api: settings.api; enabled: visible; visible: hardware.selected; Layout.fillWidth: true }
    }
    QQC.Label {
        visible: settings.setup
        Layout.fillWidth: true
        text: settings.api.translate("These options apply to this pair. You can change them later in AirPods Settings.")
        wrapMode: Text.Wrap
    }
    DeferredPage {
        id: desktop
        selected: settings.page === "Desktop" || settings.setup
        Desktop { api: settings.api; setup: settings.setup; enabled: visible; visible: desktop.selected; Layout.fillWidth: true }
    }
    K.Separator { visible: settings.setup && nearby.visible; Layout.fillWidth: true }
    Nearby {
        id: nearby
        api: settings.api
        enabled: visible
        visible: settings.page === "Nearby" ||
                 (settings.setup && settings.api.state.device?.model != null && !settings.api.headphones)
        Layout.fillWidth: true
    }
    CommandButton {
        objectName: "finishSetup"
        api: settings.api
        visible: settings.setup
        enabled: visible
        Layout.fillWidth: true
        Layout.minimumHeight: 34
        Layout.topMargin: 5
        icon.name: "dialog-ok-apply"
        text: settings.api.translate("Done")
        onClicked: settings.setupFinished()
    }
}
