import QtQuick

ReadbackTimer {
    id: toggle
    required property QtObject api
    required property string setting
    property bool available: true
    property bool deviceSetting: false
    // A sent hint can be displayed but cannot confirm a device setting.
    property int reported: {
        if (!deviceSetting) return api.state[setting] ? 1 : 0
        if (api.sent[setting] !== undefined) return -1
        return api.state.device?.settings?.[setting] ?? -1
    }
    readonly property bool displayValue: deviceSetting ? api.settings[setting] === 1 : reported === 1
    readonly property string pair: api.ready && available ? api.current : ""
    property var requests: []
    readonly property var latest: requests[requests.length - 1]
    readonly property bool value: latest?.value ?? displayValue
    readonly property bool sending: requests.some(item => !item.accepted)
    readonly property bool awaitingReport: latest === lastAccepted || api.sent[setting] !== undefined
    signal accepted(bool value)

    // Wait can skip a round trip back to the original value.
    onTriggered: if (latest === lastAccepted) requests = []
    onPairChanged: requests = []
    onReportedChanged: {
        if (!latest || reported < 0) return
        // For on → off → on, the first on report must leave both later clicks pending.
        const index = requests.findIndex(request => Number(request.value) === reported)
        requests = index < 0 ? [] : requests.slice(index + 1)
    }

    function track(value) {
        const target = toggle
        const request = {value}
        requests = requests.concat([request])
        return accepted => {
            if (!target || !target.requests.includes(request)) return
            if (accepted) {
                const edit = {value, accepted}
                target.requests = target.requests.map(item => item === request ? edit : item)
                target.startFor(edit, target.requests)
                target.accepted(value)
            } else {
                const remaining = target.requests.filter(item => item !== request)
                target.requests = target.expired(remaining[remaining.length - 1]) ? [] : remaining
            }
        }
    }

    function submit(value) {
        api.send(setting, Number(value), track(value))
    }
}
