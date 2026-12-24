import QtQuick

// A picker that holds its choice like SettingToggle does, by index instead of on or off.
Picker {
    id: picker
    required property Bridge api
    required property int reportedIndex
    inputSession: api.pickerSession
    readonly property int submittedIndex: request.latest ? request.value : -1
    // Only the latest choice matters here. Earlier replies cannot change what is displayed.
    readonly property bool sending: !!request.latest && !request.latest.accepted
    currentIndex: request.value

    function restoreIndex() { currentIndex = Qt.binding(() => request.value) }
    onModelChanged: restoreIndex()
    onInputSessionChanged: restoreIndex()

    SettingRequest {
        id: request
        api: picker.api
        // submit() names the setting, because the amount it sends can differ from the index.
        setting: ""
        reported: picker.reportedIndex
    }

    function submit(key, amount, index = amount, resetToggle = null) {
        restoreIndex()
        if (closing) return
        const reset = resetToggle?.track(false)
        const finish = request.track(index)
        api.send(key, amount, (accepted, published) => {
            if (reset) reset(accepted, published)
            finish(accepted, published)
        })
    }
}
