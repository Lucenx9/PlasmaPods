import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    readonly property bool supported: api.state.device?.model != null && !api.headphones
    // Keep newer edits through a delayed off report, but require reported consent for clicks.
    // Read enabledValue first. While the page loads, reading it sets reported, and a binding
    // that has already read reported would then loop.
    readonly property bool optionsAvailable: proximity.enabledValue || proximity.reported === 1
    readonly property bool optionsEnabled: proximity.reported === 1 && proximity.enabledValue && !proximity.sending
    spacing: 5
    SettingToggle {
        id: proximity
        api: view.api
        setting: "proximity"
        enabled: enabledValue || view.supported
        symbol: Qt.resolvedUrl("../images/bluetooth.svg")
        text: view.api.translate("Show nearby AirPods")
        onAccepted: (value, published) => {
            // Disabling proximity clears both options, even if Wait skips the off state.
            if (value) return
            lidPopup.acceptReset(published)
            autoConnect.acceptReset(published)
        }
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
        id: lidPopup
        api: view.api
        setting: "lidPopup"
        symbol: Qt.resolvedUrl("../images/bell.svg")
        text: view.api.translate("Show battery popup when the case opens")
        available: view.optionsAvailable
        enabled: view.optionsEnabled
    }
    K.Separator { Layout.fillWidth: true }
    SettingToggle {
        id: autoConnect
        api: view.api
        setting: "autoConnect"
        symbol: "network-connect"
        text: view.api.translate("Connect automatically when nearby")
        available: view.optionsAvailable
        enabled: view.optionsEnabled
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Only for this pair. A Bluetooth connection may change the output selected by your system.")
    }
}
