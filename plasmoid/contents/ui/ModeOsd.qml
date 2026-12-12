import QtQuick
import org.kde.plasma.workspace.dbus as DBus

QtObject {
    required property Bridge api
    readonly property var state: api.state
    property int previousMode: 0
    property string previousPair: ""

    signal show(string text)
    onShow: text => DBus.SessionBus.asyncCall({
        service: "org.kde.plasmashell", path: "/org/kde/osdService",
        iface: "org.kde.osdService", member: "showText",
        arguments: ["audio-headphones", text]
    })

    onStateChanged: {
        const labels = ["", "Noise Control Off", "Noise Cancellation", "Transparency", "Adaptive"]
        const mode = state.device?.settings?.mode
        const pair = state.status === "ready" && state.osd === true ? state.current : ""
        if (pair && pair === previousPair && previousMode && mode !== previousMode && labels[mode]) {
            // Let Bridge update its language binding before translating.
            Qt.callLater(() => show(api.translate(labels[mode])))
        }
        previousPair = pair ?? ""
        previousMode = labels[mode] ? mode : 0
    }
}
