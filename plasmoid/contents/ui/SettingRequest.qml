import QtQuick

Timer {
    id: requestTimer
    interval: 4000
    property var lastAccepted: null
    required property QtObject api
    required property string setting
    property bool available: true
    property int reported: api.state[setting] ? 1 : 0
    readonly property string pair: api.ready && available ? api.current : ""
    property var requests: []
    readonly property var latest: requests[requests.length - 1]
    readonly property int value: latest?.value ?? reported
    readonly property bool sending: requests.some(item => !item.accepted)
    signal accepted(int value)

    // Wait can skip a round trip back to the original value.
    onTriggered: if (latest === lastAccepted) requests = []
    onPairChanged: requests = []
    onReportedChanged: {
        if (reported < 0 || !latest) return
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
                if (target.requests.indexOf(edit) > target.requests.indexOf(target.lastAccepted)) {
                    target.lastAccepted = edit
                    target.restart()
                }
                target.accepted(value)
            } else {
                const remaining = target.requests.filter(item => item !== request)
                target.requests = !target.running && remaining[remaining.length - 1] === target.lastAccepted ? [] : remaining
            }
        }
    }

    function submit(value) {
        api.send(setting, Number(value), track(value))
    }
}
