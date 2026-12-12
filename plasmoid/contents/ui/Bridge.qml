import QtQuick
import "Translations.js" as Translations
import org.kde.plasma.workspace.dbus as DBus

QtObject {
    id: root
    readonly property string service: "io.github.Lucenx9.PlasmaPods"
    property var state: ({})
    readonly property bool ready: state.status === "ready"
    readonly property var sent: state.device?.sent ?? ({})
    readonly property var settings: Object.assign({}, state.device?.settings ?? {}, sent)
    readonly property string systemLanguage: Qt.uiLanguage || Qt.locale().uiLanguages[0] || "en"
    readonly property bool italian: state.language === 2 ||
        (!state.language && /^it($|[-_])/i.test(systemLanguage))

    readonly property bool headphones: state.device?.headphones ?? false
    readonly property string design: headphones ? "max" : (state.device?.model?.design ?? "")
    readonly property url earpiece: {
        switch (design) {
        case "classic": return Qt.resolvedUrl("../images/classic.svg")
        case "third": return Qt.resolvedUrl("../images/third.svg")
        case "open": return Qt.resolvedUrl("../images/open.svg")
        case "pro3": return Qt.resolvedUrl("../images/pro3.svg")
        case "max": return Qt.resolvedUrl("../images/max.svg")
        default: return Qt.resolvedUrl("../images/bud.svg")
        }
    }
    readonly property url chargingCase: design === "classic" ? Qt.resolvedUrl("../images/case-tall.svg")
        : design === "open" ? Qt.resolvedUrl("../images/case-compact.svg") : Qt.resolvedUrl("../images/case.svg")
    readonly property int batteryCount: headphones ? 1 :
        (state.device?.model || state.device?.levels?.some(n => n != null)) ? 3 : 0
    function supports(key) {
        return state.device?.model?.controls?.includes(key) ?? false
    }
    function translate(source) {
        return italian ? (Translations.italian[source] ?? source) : source
    }
    function errorMessage(source) {
        if (!source) return ""
        return translate(Object.prototype.hasOwnProperty.call(Translations.italian, source) ?
                         source : "Command failed. Try again.")
    }
    function label(key, title) {
        return sent[key] === undefined ? title : title + " · " + translate("sent")
    }
    property string lastError: ""
    readonly property string failure: errorMessage(lastError)
    property int commandId: 0
    onReadyChanged: { commandId++; lastError = "" }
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
        lastError = ""
        call("Set", [key, String(value)], reply => {
            if (id === commandId && reply.isError) lastError = reply.error.message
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
