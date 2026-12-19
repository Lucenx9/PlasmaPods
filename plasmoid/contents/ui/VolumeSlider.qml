import QtQuick

// Output changes do not use the hardware session's Pending edits.
PairSlider {
    required property real reportedValue
    property var requests: []
    readonly property var latest: requests[requests.length - 1]
    targetValue: latest?.amount ?? reportedValue
    onPairChanged: requests = []
    onReportedValueChanged: {
        if (reportedValue < 0 || !latest) return
        // A fresh mixer Reading retires the previous match and any skipped steps.
        if (readback.matched) {
            requests = requests.slice(requests.indexOf(readback.matched) + 1)
            if (!latest) return
        }
        const index = requests.findIndex(request => request.amount === reportedValue)
        readback.matched = reportedValue === latest.amount && index < requests.length - 1 ? latest : null
        if (index >= 0) requests = requests.slice(index + 1)
        else if (latest === readback.target) requests = []
        else expire(requests.length - 1)
    }
    // Delayed reports can still match expired steps, but a rejection cannot restore them.
    function expire(count) {
        for (let i = 0; i < count; ++i) requests[i].expired = true
        if (count === requests.length) requests = []
    }

    // Only a newer accepted edit starts a new window for a rounded device value.
    Timer {
        id: readback
        interval: 4000
        property var target: null
        property var matched: null
        onTriggered: expire(requests.indexOf(target) + 1)
    }

    onSelected: amount => {
        const request = {amount}
        requests = requests.concat([request])
        api.send(setting, amount, accepted => {
            const index = requests.indexOf(request)
            if (index < 0) return
            if (accepted) {
                if (!request.expired && index > requests.indexOf(readback.target)) {
                    readback.target = request
                    readback.restart()
                }
                return
            }
            const remaining = requests.filter(item => item !== request)
            requests = remaining[remaining.length - 1]?.expired ? [] : remaining
            if (!pressed) restore()
        })
    }
}
