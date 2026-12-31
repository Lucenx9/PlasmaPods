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
    property var previousVolume
    readonly property Timer modeNotice: Timer {
        property string label
        property double volumeUntil: 0
        // Plasma restarts the OSD on every step and has no hidden signal.
        readonly property int volumeTimeout: 1800

        function volumeShown() {
            volumeUntil = Date.now() + volumeTimeout
            if (running) {
                interval = volumeTimeout
                restart()
            }
        }

        onTriggered: {
            osd.show(osd.api.translate(label), "audio-headphones")
            label = ""
        }
    }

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
            osd.modeNotice.volumeShown()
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
        const enabled = same && state.osd === true
        const volume = state.default_output === false ? null : state.volume
        if (!same) modeNotice.volumeUntil = 0
        else if (volume != null && previousVolume != null && volume !== previousVolume)
            modeNotice.volumeShown()
        previousVolume = volume

        // Plasma shows one message at a time. Give the stem press priority
        // even when a listening mode change arrives in the same snapshot.
        const muted = state.hdMicMuted
        let label = ""
        let symbol = "audio-headphones"
        if (same && muted !== undefined && !!muted !== !!previousMuted) {
            label = muted ? "Microphone muted" : "Microphone unmuted"
            symbol = muted ? "microphone-sensitivity-muted" : "audio-input-microphone"
        } else if (enabled) {
            if (previousMode && mode !== previousMode && labels[mode]) {
                modeNotice.stop()
                modeNotice.label = labels[mode]
            } else if (settled !== undefined && conversation !== undefined && conversation !== settled) {
                label = conversation ? "Conversation Awareness on" : "Conversation Awareness off"
            }
        }
        if (!enabled || label || !labels[mode]) {
            modeNotice.stop()
            modeNotice.label = ""
        } else if (pendingMode) {
            // Keep the last confirmed mode in case this edit is rejected.
            modeNotice.stop()
        } else if (modeNotice.label && !modeNotice.running) {
            // A mode Reading can precede the first mixer update of a conversation.
            const canFade = volume != null && state.duck > 0 && state.duckMode !== 2
                && (conversation === 1 || settled === 1)
            const remaining = Math.min(modeNotice.volumeTimeout, modeNotice.volumeUntil - Date.now())
            modeNotice.interval = remaining > 0 ? remaining : (canFade ? 250 : 0)
            modeNotice.start()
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
