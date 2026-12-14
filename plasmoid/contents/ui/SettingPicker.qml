import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    id: picker
    required property Bridge api
    required property int reportedIndex
    readonly property string pair: api.ready ? api.current : ""
    property int revision: 0
    property int submittedIndex: -1
    readonly property bool sending: submittedIndex >= 0
    currentIndex: reportedIndex

    function sync() {
        currentIndex = Qt.binding(() => reportedIndex)
    }

    Timer {
        id: readback
        interval: 4000
        onTriggered: if (!picker.sending) picker.sync()
    }

    Connections {
        target: picker.api
        function onStateChanged() {
            if (!picker.sending) {
                readback.stop()
                picker.sync()
            }
        }
    }

    onModelChanged: {
        // Translating the list resets the ComboBox even with a request in flight.
        if (sending) currentIndex = submittedIndex
        else sync()
    }
    onPairChanged: {
        if (down) popup.close()
        revision++
        submittedIndex = -1
        readback.stop()
        sync()
    }

    function submit(key, amount, index = amount) {
        const version = ++revision
        readback.stop()
        submittedIndex = index
        const target = picker
        api.send(key, amount, accepted => {
            if (!target || version !== target.revision) return
            const reported = target.reportedIndex === target.submittedIndex
            target.submittedIndex = -1
            if (accepted && !reported) readback.restart()
            else target.sync()
        })
    }
}
