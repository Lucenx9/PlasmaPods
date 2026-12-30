import QtQuick
import org.kde.plasma.workspace.dbus as DBus

QtObject {
    id: osd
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
    signal showVolume(int percent, string label, string symbol)
    onShowVolume: (percent, label, symbol) => DBus.SessionBus.asyncCall({
        service: "org.kde.plasmashell", path: "/org/kde/osdService",
        iface: "org.kde.osdService", member: "mediaPlayerVolumeChanged",
        arguments: [new DBus.int32(percent), label, symbol]
    })
    property Connections volumeUpdates: Connections {
        target: osd.api
        function onVolumeFeedback(volume, muted) {
            const label = osd.api.currentPairName || "AirPods"
            const percent = Math.max(0, Math.min(100, Math.round(volume)))
            if (muted) {
                osd.showVolume(0, label, "audio-volume-muted")
            } else if (percent === 0) {
                // Plasma treats zero in mediaPlayerVolumeChanged as muted.
                osd.show(label + " · 0%", "audio-headphones")
            } else {
                osd.showVolume(percent, label, "audio-headphones")
            }
        }
    }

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
        // Plasma shows one message at a time. Give the stem press priority
        // even when a listening mode change arrives in the same snapshot.
        const muted = state.hdMicMuted
        let label = ""
        let symbol = "audio-headphones"
        if (same && muted !== undefined && !!muted !== !!previousMuted) {
            label = muted ? "Microphone muted" : "Microphone unmuted"
            symbol = muted ? "microphone-sensitivity-muted" : "audio-input-microphone"
        } else if (same && state.osd === true) {
            if (previousMode && mode !== previousMode && labels[mode]) label = labels[mode]
            else if (settled !== undefined && conversation !== undefined && conversation !== settled)
                label = conversation ? "Conversation Awareness on" : "Conversation Awareness off"
        }
        if (label) {
            // Let Bridge update its language binding before translating.
            const pickerSession = api.pickerSession
            Qt.callLater(() => {
                if (api.pickerSession === pickerSession) show(api.translate(label), symbol)
            })
        }
        previousMuted = muted
        previousSession = session
        previousRevision = revision
        previousPair = pair ?? ""
        previousMode = labels[mode] ? mode : 0
        previousConversation = conversation
    }
}
