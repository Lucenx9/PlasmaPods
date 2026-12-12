import QtQuick
import org.kde.plasma.workspace.dbus as DBus

QtObject {
    id: root
    readonly property string service: "io.github.Lucenx9.PlasmaPods"
    property var state: ({})
    readonly property bool ready: state.status === "ready"
    readonly property var sent: state.device?.sent ?? ({})
    readonly property var settings: Object.assign({}, state.device?.settings ?? {}, sent)
    function label(key, title) {
        return sent[key] === undefined ? title : title + " · inviato"
    }
    property string failure: ""
    property int commandId: 0
    onReadyChanged: { commandId++; failure = "" }
    property string previous: ""
    property var pending: null
    property Timer retry: Timer {
        interval: 2500
        onTriggered: root.watch()
    }
    function call(method, args, callback) {
        const reply = DBus.SessionBus.asyncCall({
            service: service, path: "/PlasmaPods", iface: service,
            member: method, arguments: args
        })
        function finish() {
            reply.finished.disconnect(finish)
            callback(reply)
        }
        reply.finished.connect(finish)
        if (reply.isFinished) finish()
        return reply
    }
    function send(key, value) {
        const id = ++commandId
        failure = ""
        call("Set", [key, String(value)], reply => {
            if (id === commandId && reply.isError) failure = reply.error.message
        })
    }
    function watch() {
        pending = call("Wait", [previous], reply => {
            if (reply.isError || !reply.value) {
                state = {}
                previous = ""
                retry.restart()
                return
            }
            if (previous !== reply.value) {
                previous = reply.value
                state = JSON.parse(previous)
            }
            Qt.callLater(root.watch)
        })
    }
    Component.onCompleted: watch()
}
