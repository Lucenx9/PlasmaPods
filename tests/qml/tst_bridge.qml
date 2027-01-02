import QtQuick
import QtTest
import org.kde.plasma.workspace.dbus as DBus
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "BridgeRecovery"
    when: windowShown
    property var deliver
    property int calls: 0
    readonly property DBus.string readyReply: '{"status":"ready"}'
    SignalSpy { id: updates; target: bridge; signalName: "stateChanged" }

    Pods.Bridge {
        id: bridge
        function call(method, args, callback) {
            test.calls++
            test.deliver = callback
        }
    }

    QtObject {
        id: late
        signal finished()
        property bool isFinished: false
        property int deliveries: 0
    }
    Component {
        id: temporary
        Pods.Bridge {
            function request(method, args) { return late }
        }
    }

    function test_destroy() {
        const owner = temporary.createObject(test)
        owner.call("SerialNumbers", [], () => late.deliveries++)
        owner.destroy()
        tryVerify(() => !Qt.isQtObject(owner), 500)
        late.finished()
        compare(late.deliveries, 0)
    }

    function test_service_restart_between_waits() {
        const owner = temporary.createObject(test)
        owner.serviceWatcher.watchedService = "org.freedesktop.DBus"
        verify(owner.serviceWatcher.registered)
        owner.state = {status: "ready", revision: 42}
        owner.previous = JSON.stringify(owner.state)
        owner.serviceWatcher.watchedService = ""
        compare(owner.state.revision, undefined)
        compare(owner.previous, "")
        owner.destroy()
    }

    Component { id: live; Pods.Bridge {} }

    function test_commands_stay_with_the_service_that_reported_the_pair() {
        const api = createTemporaryObject(live, test)
        tryVerify(() => api.ready && api.state.demo)
        verify(api.serviceWatcher.owner.startsWith(":"))

        // The previous owner has gone, but the replacement already offers demo-0.
        api.serviceWatcher.owner = ":9999.9999"
        let accepted
        api.send("pause", 0, ok => accepted = ok)
        tryVerify(() => accepted !== undefined)
        compare(accepted, false)
        api.serviceWatcher.watchedService = ""
        compare(api.serviceWatcher.owner, "")
    }

    Component {
        id: language
        Pods.LanguagePicker {
            api: Pods.Bridge {
                property string payload: '{"status":"offline","language":1,"revision":42}'
                property var waits: []
                property var respond
                function call(method, args, callback) {
                    if (method !== "Wait") return callback({isError: false, value: "43"})
                    waits = waits.concat([args[0]])
                    respond = callback
                    // Like Wait, return immediately on a mismatch. Bound a broken loop.
                    if (args[0] !== payload && waits.length < 5) callback({value: payload})
                }
            }
        }
    }

    function test_wait_reset_data() {
        return [
            {tag: "restart", payload: '{"status":"offline","language":2,"revision":1}'},
            {tag: "downgrade", payload: '{"status":"offline","language":2}'}
        ]
    }
    function test_wait_reset(data) {
        const page = createTemporaryObject(language, test)
        const owner = page.api
        const picker = findChild(page, "languagePicker")
        const initial = owner.payload
        tryVerify(() => owner.waits.length === 2)
        compare(picker.currentIndex, 1)
        picker.activated(0)
        compare(picker.currentIndex, 0)
        owner.payload = data.payload
        owner.respond({value: owner.payload})
        tryVerify(() => owner.waits.length >= 3)
        compare(owner.waits, ["", initial, data.payload])
        compare(owner.state.revision, JSON.parse(data.payload).revision)
        compare(picker.currentIndex, 2)
    }

    function test_wait_from_departed_owner() {
        const owner = createTemporaryObject(language, test).api
        tryVerify(() => owner.waits.length === 2)
        owner.serviceWatcher.watchedService = "org.freedesktop.DBus"
        owner.serviceWatcher.watchedService = ""
        owner.serviceWatcher.watchedService = "org.freedesktop.DBus"
        compare(owner.waits.length, 2)
        const old = owner.payload
        owner.payload = '{"status":"ready","revision":1}'
        owner.respond({value: old})
        compare(owner.previous, "")
        tryVerify(() => owner.waits.length >= 4)
        compare(owner.waits[2], "")
        compare(owner.state.revision, 1)
    }

    function test_service_returns_during_retry() {
        const owner = createTemporaryObject(language, test).api
        tryVerify(() => owner.waits.length === 2)
        const initial = owner.payload
        owner.respond({isError: true})
        owner.serviceWatcher.watchedService = ""
        verify(owner.retry.running)

        owner.payload = "" // Hold the new Wait until the service responds.
        owner.serviceWatcher.watchedService = "org.freedesktop.DBus"
        compare(owner.waits, ["", initial, ""])
        verify(!owner.retry.running)

        owner.respond({isError: true})
        verify(owner.retry.running)
        owner.retry.interval = 10
        tryVerify(() => owner.waits.length === 4)
        owner.respond({value: readyReply})
        verify(owner.ready)
    }

    function test_recover() {
        tryCompare(test, "calls", 1)
        bridge.retry.interval = 10
        deliver({value: readyReply})
        tryCompare(test, "calls", 2)
        verify(bridge.ready)
        updates.clear()
        deliver({value: readyReply})
        tryCompare(test, "calls", 3)
        compare(updates.count, 0)
        deliver({value: "{"})
        compare(bridge.ready, false)
        compare(bridge.previous, "")
        tryCompare(test, "calls", 4)
        deliver({value: "null"})
        tryCompare(test, "calls", 5)
        deliver({value: '{"status":"ready","revision":4}'})
        tryCompare(test, "calls", 6)
        compare(bridge.state.revision, 4)
        verify(bridge.ready)
        deliver({value: '{"status":"ready","revision":5}'})
        compare(bridge.state.revision, 5)
    }

    function test_coalesced_session_resets_picker_session() {
        bridge.state = {status: "ready", current: "demo-0", revision: 10, sessionRevision: 1}
        const session = bridge.pickerSession
        bridge.lastError = "Command unavailable"
        bridge.state = {status: "ready", current: "demo-0", revision: 11, sessionRevision: 1}
        compare(bridge.pickerSession, session)
        compare(bridge.lastError, "Command unavailable")
        bridge.state = {status: "ready", current: "demo-0", revision: 14, sessionRevision: 11}
        verify(bridge.pickerSession > session)
        compare(bridge.lastError, "")
        // Older services omit sessionRevision; normal updates stay in the same session.
        bridge.state = {status: "ready", current: "demo-0", revision: 15}
        const legacy = bridge.pickerSession
        bridge.state = {status: "ready", current: "demo-0", revision: 16}
        compare(bridge.pickerSession, legacy)
    }
}
