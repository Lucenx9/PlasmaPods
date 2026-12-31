import QtQuick

Timer {
    id: requestTimer
    interval: 4000
    property var lastAccepted: null
    required property QtObject api
    required property string setting
    property bool available: true
    property int reported: api.state[setting] ? 1 : 0
    property int session: !available ? -1
        : api.globalPreference(setting) ? api.serviceSession : api.pickerSession
    readonly property double revision: api.revision
    property var requests: []
    readonly property var latest: requests[requests.length - 1]
    // Older replies can still reset dependent toggles after Wait caught up with the latest choice.
    function caughtUp() { return latest?.revision && latest.revision <= revision }
    readonly property int value: caughtUp() ? reported : latest?.value ?? reported
    readonly property bool sending: requests.some(item => !item.accepted)
    signal accepted(int value, double published)

    onRevisionChanged: settle()
    function settle() {
        if (caughtUp() && !sending) requests = []
    }

    // Only older services need to match by value or time out when Wait skips a reversal.
    onTriggered: if (latest === lastAccepted) requests = []
    onSessionChanged: requests = []
    onReportedChanged: {
        if (revision || reported < 0 || !latest) return
        const index = requests.findIndex(request => Number(request.value) === reported)
        const matched = requests[index]
        // Wait can predate an unanswered call. If that call fails, show this snapshot.
        requests = requests.slice((index < 0 ? requests.indexOf(lastAccepted) : index) + 1)
        // A matching legacy snapshot retires the request. Its late reply can no longer reset dependent toggles.
        if (matched && !matched.accepted) accepted(reported, 0)
    }

    function track(value) {
        const target = requestTimer
        const request = {value}
        requests = requests.concat([request])
        return (accepted, published) => {
            if (!target || !target.requests.includes(request)) return
            if (accepted) {
                const edit = {value, accepted, revision: published}
                target.requests = target.requests.map(item => item === request ? edit : item)
                if (published) target.settle()
                else if (target.requests.indexOf(edit) > target.requests.indexOf(target.lastAccepted)) {
                    target.lastAccepted = edit
                    target.restart()
                }
                target.accepted(value, published)
            } else {
                const remaining = target.requests.filter(item => item !== request)
                target.requests = !target.running && remaining[remaining.length - 1] === target.lastAccepted ? [] : remaining
                target.settle()
            }
        }
    }

    function submit(value) {
        api.send(setting, Number(value), track(value))
    }
}
