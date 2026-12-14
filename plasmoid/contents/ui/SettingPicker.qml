import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    id: picker
    required property Bridge api
    required property int reportedIndex
    readonly property string pair: api.ready ? api.current : ""
    property int revision: 0
    property bool sending: false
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

    onModelChanged: sync()
    onPairChanged: {
        revision++
        sending = false
        readback.stop()
        sync()
    }

    function submit(key, amount) {
        const version = ++revision
        readback.stop()
        sending = true
        api.send(key, amount, accepted => {
            if (version !== revision) return
            sending = false
            if (accepted) readback.restart()
            else sync()
        })
    }
}
