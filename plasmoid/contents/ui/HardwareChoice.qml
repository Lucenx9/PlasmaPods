import QtQuick

// The same hardware choice can be presented as a list or an on/off switch.
QtObject {
    id: choice
    required property Bridge api
    required property string setting
    required property string title
    readonly property string pair: api.ready ? api.current : ""
    readonly property double revision: api.state.revision ?? 0
    readonly property var pending: waiting ?? api.state.device?.pendingEdits?.[setting]
    readonly property var value: inFlight[inFlight.length - 1]?.value ?? pending?.value ?? api.fallbackSettings[setting]
    readonly property string label: pending ? title + " · " + api.translate(pending.state)
                                            : api.fallbackLabel(setting, title)
    property var inFlight: []
    // SetFor and Wait are independent calls. Keep the accepted choice until Wait catches up.
    property var waiting: null
    onRevisionChanged: if (waiting && revision >= waiting.revision) waiting = null
    onPairChanged: {
        inFlight = []
        waiting = null
    }

    function select(value) {
        const edit = {value}
        inFlight = inFlight.concat([edit])
        const target = choice
        api.send(setting, value, (accepted, published) => {
            if (!target) return
            const index = target.inFlight.indexOf(edit)
            if (index < 0) return
            if (!accepted) {
                target.inFlight = target.inFlight.filter(item => item !== edit)
                return
            }
            target.waiting = published > target.revision ? {value, revision: published, state: "sent"} : null
            target.inFlight = target.inFlight.slice(index + 1)
        })
    }
}
