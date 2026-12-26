import QtQuick
import org.kde.plasma.workspace.dbus as DBus

QtObject {
    required property Bridge api
    readonly property var state: api.state
    property int previousMode: 0
    property var previousConversation
    property var previousMuted
    property string previousPair: ""
    property double previousRevision: 0
    property double previousSession: 0

    signal show(string text, string symbol)
    onShow: (text, symbol) => DBus.SessionBus.asyncCall({
        service: "org.kde.plasmashell", path: "/org/kde/osdService",
        iface: "org.kde.osdService", member: "showText",
        arguments: [symbol, text]
    })

    onStateChanged: {
        const labels = ["", "Noise Control Off", "Noise Cancellation", "Transparency", "Adaptive"]
        const pair = state.status === "ready" ? state.current : ""
        const revision = state.revision ?? 0
        const session = state.sessionRevision ?? 0
        const same = pair && pair === previousPair && session === previousSession && revision >= previousRevision
        const settled = same ? previousConversation : undefined
        // While a choice is pending, a Reading can still answer an earlier one.
        const pendingMode = state.device?.pendingEdits?.mode ?? state.pending
        const mode = pendingMode ? (same ? previousMode : 0) : state.device?.settings?.mode
        const edits = state.device?.pendingEdits ?? state.device?.sent
        const conversation = edits?.conversation === undefined ? state.device?.settings?.conversation : settled
        // Muting with the stem has no other feedback, so this ignores the setting.
        const muted = state.hdMicMuted
        if (same && muted !== undefined && !!muted !== !!previousMuted) {
            const label = muted ? "Microphone muted" : "Microphone unmuted"
            Qt.callLater(() => show(api.translate(label), muted ? "microphone-sensitivity-muted" : "audio-input-microphone"))
        }
        if (same && state.osd === true) {
            let label = ""
            if (previousMode && mode !== previousMode && labels[mode]) label = labels[mode]
            else if (settled !== undefined && conversation !== undefined && conversation !== settled)
                label = conversation ? "Conversation Awareness on" : "Conversation Awareness off"
            // Let Bridge update its language binding before translating.
            if (label) Qt.callLater(() => show(api.translate(label), "audio-headphones"))
        }
        previousMuted = muted
        previousSession = session
        previousRevision = revision
        previousPair = pair ?? ""
        previousMode = labels[mode] ? mode : 0
        previousConversation = conversation
    }
}
