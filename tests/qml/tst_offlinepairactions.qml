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
