import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 5
    Toggle {
        api: view.api
        objectName: "proximity"
        symbol: "network-bluetooth"
        text: view.api.translate("Show nearby AirPods")
        enabledValue: view.api.state.proximity ?? false
        onChange: v => view.api.send("proximity", Number(v))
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
    Toggle {
        api: view.api
        objectName: "lidPopup"
        symbol: "notifications"
        text: view.api.translate("Show battery popup when the case opens")
        enabled: !!view.api.state.proximity
        enabledValue: view.api.state.lidPopup ?? false
        onChange: v => view.api.send("lidPopup", Number(v))
    }
    K.Separator { Layout.fillWidth: true }
    Toggle {
        api: view.api
        objectName: "autoConnect"
        symbol: "network-connect"
        text: view.api.translate("Connect automatically when nearby")
        enabled: !!view.api.state.proximity
        enabledValue: view.api.state.autoConnect ?? false
        onChange: v => view.api.send("autoConnect", Number(v))
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Only for this pair. A Bluetooth connection may change the output selected by your system.")
    }
}
