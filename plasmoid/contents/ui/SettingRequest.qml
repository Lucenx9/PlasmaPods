import QtQuick

ReadbackTimer {
    id: requestTimer
    required property QtObject api
    required property string setting
    property bool available: true
    property bool deviceSetting: false
    readonly property int sentValue: api.sent[setting] ?? -1
    // A sent hint can be displayed but cannot confirm a device setting.
    property int reported: {
        if (!deviceSetting) return api.state[setting] ? 1 : 0
        if (sentValue >= 0) return -1
        return api.state.device?.settings?.[setting] ?? -1
    }
    property int displayValue: deviceSetting ? (api.settings[setting] ?? 0) : reported
    readonly property string pair: api.ready && available ? api.current : ""
    property var requests: []
    readonly property var latest: requests[requests.length - 1]
    readonly property int value: latest?.value ?? displayValue
    readonly property bool sending: requests.some(item => !item.accepted)
    // Only device settings display the sent choice after the local edit expires.
    readonly property bool awaitingReport: latest === lastAccepted ||
        (sentValue >= 0 && (!deviceSetting || running || sending))
    signal accepted(int value)

    // Wait can skip a round trip back to the original value.
    onTriggered: if (latest === lastAccepted) requests = []
    onSentValueChanged: {
        if (!deviceSetting || sentValue < 0) return
        // Restored choices have no local edit to start the readback timer.
        if (!latest) restart()
        // The service filters earlier Allow Off replies. Start matching at the
        // last accepted click so a skipped update in On → Off → On cannot make
        // the first On hide a rejection of the last one.
        else if (setting === "allowOff" && requests.length > 1) {
            const accepted = requests.indexOf(lastAccepted)
            const index = requests.findIndex((request, i) => i >= accepted && Number(request.value) === sentValue)
            if (index > 0) requests = requests.slice(index)
        }
    }
    onPairChanged: {
        requests = []
        if (deviceSetting && sentValue >= 0) restart()
    }
    onReportedChanged: {
        if (!latest || reported < 0) return
        // For on → off → on, the first on report must leave both later clicks pending.
        const index = requests.findIndex(request => Number(request.value) === reported)
        requests = index < 0 ? [] : requests.slice(index + 1)
    }

    function track(value) {
        const target = requestTimer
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
