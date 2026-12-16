import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    id: picker
    // The ComboBox handles keyboard navigation, including with a KDE Menu popup.
    popup.focus: false
    property bool invalidated: false
    popup.onClosed: invalidated = false
    required property Bridge api
    required property int reportedIndex
    property int confirmedIndex: reportedIndex
    readonly property string pair: api.ready ? api.current : ""
    property var submission: null
    readonly property int submittedIndex: submission?.index ?? -1
    property int initialFallback: -1
    property var earlierTargets: []
    readonly property bool sending: submittedIndex >= 0 && !readback.running
    currentIndex: reportedIndex

    function sync() {
        readback.stop()
        earlierTargets = []
        submission = null
        currentIndex = Qt.binding(() => reportedIndex)
    }

    Timer {
        id: readback
        interval: 4000
        onTriggered: picker.sync()
    }

    onConfirmedIndexChanged: {
        if (submittedIndex < 0 || confirmedIndex < 0) return
        const unchanged = confirmedIndex === initialFallback
        initialFallback = -1
        if (unchanged) return
        // In 1 → 2 → 1 the first report of 1 can still precede 2.
        // Keep the matching step until the next distinct report.
        const step = earlierTargets.findIndex(entry => entry.index === confirmedIndex)
        if (step >= 0) earlierTargets.splice(0, step)
        else if (sending && confirmedIndex === submittedIndex) earlierTargets = []
        else sync()
    }

    Connections {
        target: picker.api
        function onStateChanged() {
            // An unrelated snapshot can predate a mode change that resets another setting.
            if (picker.submission?.reset) return
            // A matching sent hint may arrive before the first device report.
            if (!picker.sending && !picker.earlierTargets.length &&
                    picker.reportedIndex !== picker.submittedIndex) picker.sync()
        }
    }

    onModelChanged: {
        // Translating the list resets the ComboBox even with a request in flight.
        if (submittedIndex >= 0) currentIndex = submittedIndex
        else sync()
    }
    onPairChanged: {
        if (popup?.visible) {
            invalidated = true
            popup.close()
        }
        sync()
    }

    function submit(key, amount, index = amount, resetToggle = null) {
        // Return can activate the old selection during the exit transition.
        if (invalidated) {
            sync()
            return
        }
        // Wait can deliver an earlier selection after the latest SetFor succeeds.
        if (submission) earlierTargets.push(submission)
        else initialFallback = confirmedIndex < 0 ? reportedIndex : -1
        const choice = {index, reset: resetToggle?.track(false)}
        readback.stop()
        submission = choice
        currentIndex = index
        const target = picker
        api.send(key, amount, accepted => {
            if (choice.reset) choice.reset(accepted)
            if (!target) return
            choice.accepted = accepted
            if (choice !== target.submission) {
                if (!accepted) target.earlierTargets = target.earlierTargets.filter(entry => entry !== choice)
                return
            }
            if (!accepted) {
                // A rejected reversal leaves the preceding selection in effect.
                target.submission = target.earlierTargets.pop() ?? null
                if (!target.submission) return target.sync()
                target.currentIndex = target.submittedIndex
                if (!target.submission.accepted) return
            }
            if (target.confirmedIndex !== target.submittedIndex || target.earlierTargets.length)
                readback.restart()
            else target.sync()
        })
    }
}
