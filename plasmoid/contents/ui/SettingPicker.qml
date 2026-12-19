import QtQuick

// Service preferences can receive an older Wait snapshot after a successful reply.
Picker {
    id: picker
    required property Bridge api
    required property int reportedIndex
    readonly property string pair: api.ready ? api.current : ""
    property var choices: []
    readonly property var latest: choices[choices.length - 1]
    readonly property int submittedIndex: latest?.index ?? -1
    readonly property bool sending: !!latest && latest !== readback.lastAccepted
    currentIndex: submittedIndex >= 0 ? submittedIndex : reportedIndex

    function restoreIndex() {
        currentIndex = Qt.binding(() => submittedIndex >= 0 ? submittedIndex : reportedIndex)
    }
    onModelChanged: restoreIndex()
    onPairChanged: {
        if (popup?.visible) popup.close()
        readback.stop()
        choices = []
        restoreIndex()
    }
    ReadbackTimer {
        id: readback
        onTriggered: if (picker.latest === lastAccepted) picker.choices = []
    }
    onReportedIndexChanged: {
        if (!latest || reportedIndex < 0) return
        const index = choices.findIndex(item => item.index === reportedIndex)
        if (index >= 0 && index < choices.length - 1 && latest.intermediate !== reportedIndex) {
            latest.intermediate = reportedIndex
            choices = choices.slice(index)
        } else if (sending && reportedIndex === submittedIndex) choices = [latest]
        else choices = []
    }

    function submit(key, amount, index = amount, resetToggle = null) {
        restoreIndex()
        if (closing) return
        const reset = resetToggle?.track(false)
        const choice = {index}
        choices = choices.concat([choice])
        const target = picker
        api.send(key, amount, accepted => {
            if (reset) reset(accepted)
            if (!target || !target.choices.includes(choice)) return
            if (accepted) readback.startFor(choice, target.choices)
            else target.choices = target.choices.filter(item => item !== choice)
            if (target.sending) return
            if (readback.expired(target.latest) ||
                    (target.choices.length === 1 && target.reportedIndex === target.submittedIndex))
                target.choices = []
        })
    }
}
