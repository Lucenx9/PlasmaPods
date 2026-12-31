import QtQuick

Toggle {
    id: control
    required property string setting
    property alias available: request.available
    property alias reported: request.reported
    readonly property bool sending: request.sending
    readonly property bool pending: !!request.latest
    signal accepted(bool value, double published)
    signal observed(bool value)

    function track(value) { return request.track(value) }
    function acceptReset(published) {
        const finish = track(false)
        finish(true, published)
    }
    function discardRequests() { request.requests = [] }

    objectName: setting
    enabled: available
    enabledValue: request.value
    onChange: value => request.submit(value)
    SettingRequest {
        id: request
        api: control.api
        setting: control.setting
        onAccepted: (value, published) => control.accepted(value, published)
        onObserved: value => control.observed(value)
    }
}
