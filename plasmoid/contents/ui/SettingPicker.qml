import QtQuick

// Service preferences can receive an older Wait snapshot after a successful reply.
Picker {
    id: picker
    required property Bridge api
    required property int reportedIndex
    readonly property int session: api.pickerSession
    property var choices: []
    readonly property var latest: choices[choices.length - 1]
    readonly property int submittedIndex: latest?.index ?? -1
    readonly property bool sending: !!latest && !latest.revision && latest !== legacy.lastAccepted
    readonly property double revision: api.revision
    onRevisionChanged: if (choices[0]?.revision <= revision) choices = choices.slice(1)
    currentIndex: submittedIndex >= 0 ? submittedIndex : reportedIndex

    function restoreIndex() {
        currentIndex = Qt.binding(() => submittedIndex >= 0 ? submittedIndex : reportedIndex)
    }
    onModelChanged: restoreIndex()
    onSessionChanged: {
        if (popup?.visible) popup.close()
        legacy.stop()
        choices = []
        restoreIndex()
    }
    Timer {
        id: legacy
        interval: 4000
        property var lastAccepted: null
        onTriggered: if (picker.latest === lastAccepted) picker.choices = []
    }
    onReportedIndexChanged: {
        // Only older services without revisions need to reconcile by index.
        if (revision || !latest || reportedIndex < 0) return
        const index = choices.findIndex(item => item.index === reportedIndex)
        if (index < 0 && sending) {
            // Wait can predate any outstanding reply. If those calls fail, show this snapshot.
            choices = choices.slice(choices.indexOf(legacy.lastAccepted) + 1)
        } else if (index >= 0 && index < choices.length - 1 && latest.intermediate !== reportedIndex) {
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
        api.send(key, amount, (accepted, published) => {
            if (reset) reset(accepted, published)
            if (!target) return
            const position = target.choices.indexOf(choice)
            if (position < 0) return
            if (accepted && published) {
                const newer = target.choices.slice(position + 1)
                if (published > target.revision) newer.unshift({index, revision: published})
                target.choices = newer
                return
            }
            if (!accepted) target.choices = target.choices.filter(item => item !== choice)
            else if (position > target.choices.indexOf(legacy.lastAccepted)) {
                legacy.lastAccepted = choice
                legacy.restart()
            }
            if (target.revision || target.sending) return
            if ((!legacy.running && target.latest === legacy.lastAccepted) ||
                    (target.choices.length === 1 && target.reportedIndex === target.submittedIndex))
                target.choices = []
        })
    }
}
