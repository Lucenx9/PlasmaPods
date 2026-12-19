import QtQuick

Picker {
    id: picker
    required property Bridge api
    required property int reportedIndex
    property int confirmedIndex: reportedIndex
    property var deviceReport: null
    readonly property string pair: api.ready ? api.current : ""
    property var submission: null
    readonly property int submittedIndex: submission?.index ?? -1
    property int initialFallback: -1
    property var earlierTargets: []
    readonly property bool sending: submittedIndex >= 0 && submission !== readback.lastAccepted
    currentIndex: reportedIndex

    function sync() {
        readback.stop()
        earlierTargets = []
        submission = null
        currentIndex = Qt.binding(() => reportedIndex)
    }

    ReadbackTimer {
        id: readback
        onTriggered: if (picker.submission === lastAccepted) picker.sync()
    }

    onDeviceReportChanged: {
        if (!submission) return
        // Wait can skip the sent hint. A change to either field identifies one new report.
        const previous = submission.report
        submission.report = deviceReport
        if (!deviceReport) return
        const {index, savedIndex} = deviceReport
        if (previous?.index === index && previous.savedIndex === savedIndex) return
        // In 1 → 0 → 1, seeing the saved 0 accounts for the first 1 even if Wait skipped it.
        const step = earlierTargets.findIndex(choice => !choice.accountedFor && choice.index === savedIndex)
        if (step >= 0) {
            for (let i = 0; i <= step; ++i) earlierTargets[i].accountedFor = true
        } else if (savedIndex === submittedIndex && earlierTargets.every(choice => choice.accountedFor)) sync()
    }

    onConfirmedIndexChanged: {
        if (submittedIndex < 0 || confirmedIndex < 0) return
        // A report of the shown fallback confirms nothing unless that was the choice.
        const unchanged = confirmedIndex === initialFallback && confirmedIndex !== submittedIndex
        initialFallback = -1
        if (unchanged) return
        // Keep the earlier choice for rollback. A second report of the same
        // value after the latest send can be the device declining that edit.
        let step = earlierTargets.findIndex(entry => entry.index === confirmedIndex)
        if (step < 0 && deviceReport && deviceReport.savedIndex !== submittedIndex)
            step = earlierTargets.findIndex(entry => entry.index === deviceReport.savedIndex)
        if (step >= 0 && submission.intermediate !== confirmedIndex) {
            submission.intermediate = confirmedIndex
            earlierTargets.splice(0, step)
        } else if (sending && confirmedIndex === submittedIndex) earlierTargets = []
        else sync()
    }

    Connections {
        target: picker.api
        function onStateChanged() {
            // A snapshot can predate an accepted desktop preference. Only hardware
            // pickers need to reconcile a sent hint with an unchanged device report.
            if (!picker.submission?.deviceSetting) return
            // A send for an earlier edit can still be followed by its own report.
            if (picker.confirmedIndex < 0 && picker.reportedIndex !== picker.submittedIndex)
                picker.submission.intermediate = -1
            if (!picker.sending && !picker.earlierTargets.length &&
                    picker.reportedIndex !== picker.submittedIndex) picker.sync()
        }
    }

    function restoreIndex() {
        if (submittedIndex >= 0) currentIndex = submittedIndex
        else sync()
    }
    // Translating the list resets the ComboBox even with a request in flight.
    onModelChanged: restoreIndex()
    onPairChanged: {
        if (popup?.visible) {
            popup.close()
        }
        sync()
    }

    function submit(key, amount, index = amount, resetToggle = null) {
        // Return can activate the old selection during the exit transition.
        if (closing) {
            restoreIndex()
            return
        }
        // Wait can deliver an earlier selection after the latest SetFor succeeds.
        if (submission) earlierTargets.push(submission)
        else initialFallback = confirmedIndex < 0 && api.sent[key] === undefined ? reportedIndex : -1
        const reset = resetToggle?.track(false)
        const choice = {index, deviceSetting: api.supports(key), report: deviceReport}
        submission = choice
        currentIndex = index
        const target = picker
        api.send(key, amount, accepted => {
            if (reset) reset(accepted)
            if (!target) return
            if (accepted) readback.startFor(choice, target.earlierTargets.concat([target.submission]))
            if (choice !== target.submission) {
                if (!accepted) target.earlierTargets = target.earlierTargets.filter(entry => entry !== choice)
                return
            }
            if (!accepted) {
                // Only restore an older edit while its device report is still outstanding.
                const previous = target.earlierTargets.pop()
                if (!previous || previous.accountedFor || readback.expired(previous)) return target.sync()
                target.submission = previous
                target.currentIndex = target.submittedIndex
                if (target.sending) return
            }
            if (target.confirmedIndex === target.submittedIndex && !target.earlierTargets.length)
                target.sync()
        })
    }
}
