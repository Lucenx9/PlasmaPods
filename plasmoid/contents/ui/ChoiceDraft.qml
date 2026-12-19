import QtQuick

QtObject {
    id: choice
    required property QtObject api
    required property string setting
    property int session: api.pickerSession
    signal legacyAccepted(int value)
    readonly property double revision: api.revision
    property var inFlight: []
    readonly property var draft: inFlight[inFlight.length - 1]?.value ?? waiting?.value
    // SetFor and Wait are independent calls. Keep the accepted choice until Wait catches up.
    property var waiting: null
    onRevisionChanged: if (waiting && revision >= waiting.revision) waiting = null
    onSessionChanged: {
        inFlight = []
        waiting = null
    }

    function select(value, finished = null) {
        const edit = {value}
        inFlight = inFlight.concat([edit])
        const target = choice
        api.send(setting, value, (accepted, published) => {
            if (!target) return
            const index = target.inFlight.indexOf(edit)
            if (index < 0) return
            if (!accepted) {
                target.inFlight = target.inFlight.filter(item => item !== edit)
            } else {
                if (!published) target.legacyAccepted(value)
                target.waiting = published > target.revision ? {value, revision: published, state: "sent"} : null
                target.inFlight = target.inFlight.slice(index + 1)
            }
            if (finished) finished(accepted)
        })
    }
}
