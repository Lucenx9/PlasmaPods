import QtQuick

// A picker that holds its choice like SettingToggle does, by index instead of on or off.
Picker {
    required property SettingRequest request
    inputSession: request.api.pickerSession
    readonly property int submittedIndex: request.latest ? request.value : -1
    // Only the latest choice matters here. Earlier replies cannot change what is displayed.
    readonly property bool sending: !!request.latest && !request.latest.accepted
    currentIndex: request.value

    function restoreIndex() { currentIndex = Qt.binding(() => request.value) }
    onModelChanged: restoreIndex()
    onInputSessionChanged: restoreIndex()

    function submit(amount, index = amount, resetToggle = null) {
        restoreIndex()
        if (closing) return
        const reset = resetToggle?.track(false)
        const finish = request.track(index)
        request.api.send(request.setting, amount, (accepted, published) => {
            if (reset) reset(accepted, published)
            finish(accepted, published)
        })
    }
}
