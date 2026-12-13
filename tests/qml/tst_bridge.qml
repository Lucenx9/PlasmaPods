import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "BridgeRecovery"
    when: windowShown
    property var deliver
    property int calls: 0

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

    function test_recover() {
        tryCompare(test, "calls", 1)
        bridge.retry.interval = 10
        deliver({value: '{"status":"ready"}'})
        tryCompare(test, "calls", 2)
        verify(bridge.ready)
        deliver({value: "{"})
        compare(bridge.ready, false)
        compare(bridge.previous, "")
        tryCompare(test, "calls", 3)
        deliver({value: "null"})
        tryCompare(test, "calls", 4)
        deliver({value: '{"status":"ready"}'})
        verify(bridge.ready)
    }
}
