import QtQuick

Timer {
    id: toggle
    required property QtObject api
    required property string setting
    // Use -1 for a missing report. A typed value ignores unchanged snapshots.
    required property int reported
    property bool displayValue: reported === 1
    readonly property string pair: api.ready ? api.current : ""
    property var requests: []
    readonly property var latest: requests[requests.length - 1]
    readonly property bool value: latest?.value ?? displayValue
    readonly property bool awaitingReport: running || api.sent[setting] !== undefined

    // Wait can skip a round trip back to the original value.
    interval: 4000
    running: latest?.accepted ?? false
    onTriggered: requests = []
    onPairChanged: requests = []
    onReportedChanged: {
        if (!latest || reported < 0) return
        // For on → off → on, the first on report must leave both later clicks pending.
        const index = requests.findIndex(request => Number(request.value) === reported)
        requests = index < 0 ? [] : requests.slice(index + 1)
    }

    function submit(value) {
        const target = toggle
        const request = {value}
        requests = requests.concat([request])
        api.send(setting, Number(value), accepted => {
            if (!target || !target.requests.includes(request)) return
            target.requests = accepted
                ? target.requests.map(item => item === request ? {value, accepted} : item)
                : target.requests.filter(item => item !== request)
        })
    }
}
