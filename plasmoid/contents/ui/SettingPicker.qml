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
    property int revision: 0
    property int submittedIndex: -1
    property int initialFallback: -1
    property var earlierTargets: []
    readonly property bool sending: submittedIndex >= 0 && !readback.running
    signal selectionAccepted(int index, int version)
    currentIndex: reportedIndex

    function sync() {
        readback.stop()
        earlierTargets = []
        submittedIndex = -1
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
        revision++
        sync()
    }

    function submit(key, amount, index = amount) {
        // Return can activate the old selection during the exit transition.
        if (invalidated) {
            sync()
            return
        }
        // Wait can deliver an earlier selection after the latest SetFor succeeds.
        if (submittedIndex >= 0) earlierTargets.push({version: revision, index: submittedIndex})
        else initialFallback = confirmedIndex < 0 ? reportedIndex : -1
        const version = ++revision
        readback.stop()
        submittedIndex = index
        currentIndex = index
        const target = picker
        api.send(key, amount, accepted => {
            if (!target) return
            if (accepted) target.selectionAccepted(index, version)
            if (version !== target.revision) {
                if (!accepted) target.earlierTargets = target.earlierTargets.filter(entry => entry.version !== version)
                return
            }
            if (accepted && target.submittedIndex >= 0 &&
                    (target.confirmedIndex !== target.submittedIndex || target.earlierTargets.length))
                readback.restart()
            else target.sync()
        })
    }
}
