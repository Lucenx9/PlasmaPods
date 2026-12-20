import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "OfflinePairActions"
    when: windowShown
    width: 402
    height: 562
    visible: true
    property var commands: []
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push([method, args])
            callback({isError:false})
        }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    function report(ids) {
        bridge.state = {status:"multiple", pairs:ids.map(id => ({id, name:id})),
                        keyRemovals:{one:"failed", two:"failed"}}
    }
    function cleanup() {
        bridge.state = {}
        commands = []
    }
    function test_reconnect_data() {
        return [{tag:"key"}, {tag:"mouse", mouse:true}, {tag:"refresh", same:true}, {tag:"restart", restart:true},
                {tag:"retry-to-connect", retry:true}, {tag:"action-only", unavailable:true}]
    }
    function test_reconnect(data) {
        function offline(id) {
            bridge.state = {status:"offline", current:id, pairs:[{id, name:id, connected:false}]}
        }
        if (data.retry) bridge.state = {status:"radio", pairs:[]}
        else if (data.unavailable) bridge.state = {status:"unavailable", current:"two", pairs:[{id:"two", name:"two"}]}
        else offline("one")
        if (data.restart) bridge.state = Object.assign({}, bridge.state, {revision:42})
        const button = findChild(panel, "reconnect")
        tryVerify(() => button.visible && button.width > 0)
        verify(waitForPolish(panel))
        if (data.mouse) mousePress(button)
        else {
            button.forceActiveFocus(Qt.TabFocusReason)
            keyPress(Qt.Key_Space)
        }
        verify(button.pressed)
        if (data.restart) bridge.state = Object.assign({}, bridge.state, {revision:1})
        else offline(data.same ? "one" : "two")
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        if (data.same) {
            compare(commands, [["SetFor", ["one", "connect", "1"]]])
            return
        }
        compare(commands, [])
        mouseClick(button)
        compare(commands, [["SetFor", [data.restart ? "one" : "two", "connect", "1"]]])
    }
    function test_idle_focus() {
        report(["one","two"])
        const picker = findChild(panel, "offlinePicker")
        const retry = findChild(picker.parent, "retryKeys")
        retry.forceActiveFocus(Qt.TabFocusReason)
        verify(retry.activeFocus)
        verify(retry.visualFocus)
        report(["two","three"])
        verify(retry.activeFocus)
        verify(retry.visualFocus)
        keyClick(Qt.Key_Space)
        compare(commands, [["Set", ["retryKeys", "two"]]])
    }
    function test_reuse_data() {
        return [{tag:"retry-key", retry:true}, {tag:"retry-mouse", retry:true, mouse:true},
                {tag:"forget-key"}, {tag:"forget-mouse", mouse:true},
                {tag:"refresh", retry:true, refresh:true}]
    }
    function test_reuse(data) {
        report(["one","two"])
        const picker = findChild(panel, "offlinePicker")
        const button = findChild(picker.parent, data.retry ? "retryKeys" : "forgetPair")
        tryVerify(() => button.visible && button.width > 0)
        waitForRendering(panel, 100)
        const dialog = findChild(button.parent, "confirmForget")
        if (data.mouse) mousePress(button)
        else {
            button.forceActiveFocus(Qt.TabFocusReason)
            keyPress(Qt.Key_Space)
        }
        verify(button.pressed)
        // A catalog refresh can replace a row without changing the pair count.
        report(data.refresh ? ["one","two"] : ["two","three"])
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        if (data.refresh) {
            compare(commands, [["Set", ["retryKeys", "one"]]])
            return
        }
        compare(commands, [])
        verify(!dialog.visible)
        mouseClick(button)
        if (data.retry) compare(commands, [["Set", ["retryKeys", "two"]]])
        else {
            tryCompare(dialog, "opened", true)
            compare(findChild(dialog, "forgetName").text, "two")
            dialog.reject()
            tryCompare(dialog, "visible", false)
        }
    }
}
