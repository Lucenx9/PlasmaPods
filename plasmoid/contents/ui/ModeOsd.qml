import QtQuick
import org.kde.plasma.workspace.dbus as DBus

QtObject {
    required property Bridge api
    readonly property var state: api.state
    property int previousMode: 0
    property var previousConversation
    property string previousPair: ""
    property double previousRevision: 0
    property double previousSession: 0

    signal show(string text)
    onShow: text => DBus.SessionBus.asyncCall({
        service: "org.kde.plasmashell", path: "/org/kde/osdService",
        iface: "org.kde.osdService", member: "showText",
        arguments: ["audio-headphones", text]
    })

    onStateChanged: {
        const labels = ["", "Noise Control Off", "Noise Cancellation", "Transparency", "Adaptive"]
        const pair = state.status === "ready" && state.osd === true ? state.current : ""
        const revision = state.revision ?? 0
        const session = state.sessionRevision ?? 0
        const same = pair && pair === previousPair && session === previousSession && revision >= previousRevision
        const settled = same ? previousConversation : undefined
        // While a choice is pending, a Reading can still answer an earlier one.
        const pendingMode = state.device?.pendingEdits?.mode ?? state.pending
        const mode = pendingMode ? (same ? previousMode : 0) : state.device?.settings?.mode
        const edits = state.device?.pendingEdits ?? state.device?.sent
        const conversation = edits?.conversation === undefined ? state.device?.settings?.conversation : settled
        if (same) {
            let label = ""
            if (previousMode && mode !== previousMode && labels[mode]) label = labels[mode]
            else if (settled !== undefined && conversation !== undefined && conversation !== settled)
                label = conversation ? "Conversation Awareness on" : "Conversation Awareness off"
            // Let Bridge update its language binding before translating.
            if (label) Qt.callLater(() => show(api.translate(label)))
        }
        previousSession = session
        previousRevision = revision
        previousPair = pair ?? ""
        previousMode = labels[mode] ? mode : 0
        previousConversation = conversation
    }
}
