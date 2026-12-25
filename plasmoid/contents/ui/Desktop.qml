import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    readonly property bool supportsModes: api.supports("mode")
    // The setup page shows only the options that start off and are easy to miss.
    property bool setup: false
    spacing: 5
    Repeater {
        model: [
            ["indicator", "Show battery percentage in panel", "battery-full-symbolic"],
            ["popup", "Connection Notification", "notifications-symbolic"],
            ["alerts", "Low battery alerts at 20% and 10%", "battery-low"],
            ["osd", "Show listening mode changes on screen", "preferences-desktop-display-randr-symbolic"],
            ["exportBattery", "Share battery level with Plasma", "battery-good"]
        ]
        SettingToggle {
            required property var modelData
            api: view.api
            setting: modelData[0]
            symbol: modelData[2]
            text: view.api.translate(modelData[1])
            available: setting !== "osd" || view.supportsModes
            visible: available && (!view.setup || ["osd", "exportBattery"].includes(setting))
            enabled: visible
        }
    }
    QQC.Label {
        visible: !!view.api.state.exportBattery && !!view.api.state.battery_unavailable
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: view.api.translate("Battery sharing is unavailable or another provider is active.")
    }
    K.Separator { visible: view.supportsModes && !view.setup; Layout.fillWidth: true }
    QQC.Label {
        visible: view.supportsModes && !view.setup
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Assign listening modes in System Settings → Keyboard → Shortcuts → PlasmaPods.")
    }
}
