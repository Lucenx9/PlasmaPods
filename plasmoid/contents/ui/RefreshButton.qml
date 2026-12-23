import QtQuick

// Reopens the control session, which makes the AirPods report their settings.
SettingsButton {
    objectName: "refreshOne"
    visible: api.canRefresh
    enabled: visible
    title: api.translate("Refresh controls")
    icon.name: "view-refresh"
    onClicked: api.send("refreshOne", 1)
}
