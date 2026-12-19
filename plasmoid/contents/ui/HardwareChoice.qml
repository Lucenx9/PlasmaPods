import QtQuick

// The same hardware choice can be presented as a list or an on/off switch.
QtObject {
    id: choice
    required property Bridge api
    required property string setting
    required property string title
    readonly property string pair: api.ready ? api.current : ""
    readonly property var pending: api.state.device?.pendingEdits?.[setting]
    readonly property var value: inFlight[inFlight.length - 1]?.value ?? pending?.value ?? api.fallbackSettings[setting]
    readonly property string label: pending ? title + " · " + api.translate(pending.state)
                                            : api.fallbackLabel(setting, title)
    property var inFlight: []
    onPairChanged: inFlight = []

    function select(value) {
        const edit = {value}
        inFlight = inFlight.concat([edit])
        const target = choice
        api.send(setting, value, accepted => {
            if (!target) return
            const index = target.inFlight.indexOf(edit)
            if (index < 0) return
            // A successful reply supersedes older calls. A failure drops only this choice.
            target.inFlight = accepted ? target.inFlight.slice(index + 1)
                                       : target.inFlight.filter(item => item !== edit)
        })
    }
}
