import QtQuick

Toggle {
    id: control
    required property string setting
    property alias available: request.available
    property alias deviceSetting: request.deviceSetting
    property alias reported: request.reported
    property alias displayValue: request.displayValue
    readonly property bool sending: request.sending
    readonly property bool awaitingReport: request.awaitingReport
    signal accepted(bool value)

    function track(value) { return request.track(value) }
    function acceptReset() {
        const finish = track(false)
        finish(true)
    }

    objectName: setting
    enabled: available
    enabledValue: request.value
    onChange: value => request.submit(value)
    SettingRequest {
        id: request
        api: control.api
        setting: control.setting
        onAccepted: value => control.accepted(value)
    }
}
