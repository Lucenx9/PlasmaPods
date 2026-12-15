import QtQuick

Toggle {
    id: control
    required property string setting
    property alias available: request.available
    property alias deviceSetting: request.deviceSetting
    property alias reported: request.reported
    readonly property bool awaitingReport: request.awaitingReport

    objectName: setting
    enabled: available
    enabledValue: request.value
    onChange: value => request.submit(value)
    ToggleRequest {
        id: request
        api: control.api
        setting: control.setting
    }
}
