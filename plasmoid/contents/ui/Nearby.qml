import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 5
    SettingToggle {
        api: view.api
        setting: "proximity"
        symbol: "network-bluetooth"
        text: view.api.translate("Show nearby AirPods")
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: view.api.translate("Uses Bluetooth LE and saves this pair’s proximity keys in KWallet to show available battery readings. Turning it off requests key removal.")
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Nearby readings stay in memory for 15 minutes.")
    }
    K.Separator { Layout.fillWidth: true }
    SettingToggle {
        api: view.api
        setting: "lidPopup"
        symbol: "notifications"
        text: view.api.translate("Show battery popup when the case opens")
        available: !!view.api.state.proximity
    }
    K.Separator { Layout.fillWidth: true }
    SettingToggle {
        api: view.api
        setting: "autoConnect"
        symbol: "network-connect"
        text: view.api.translate("Connect automatically when nearby")
        available: !!view.api.state.proximity
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Only for this pair. A Bluetooth connection may change the output selected by your system.")
    }
}
