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
            return null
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
        updates.clear()
        deliver({value: '{"status":"offline","revision":3}'})
        tryCompare(test, "calls", 7)
        compare(updates.count, 0)
        compare(bridge.state.revision, 4)
        verify(bridge.ready)
        deliver({value: '{"status":"ready","revision":5}'})
        compare(bridge.state.revision, 5)
    }
}
