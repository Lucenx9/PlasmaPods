import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "PairPicker"
    width: 335
    height: 345
    visible: true
    when: windowShown
    property var commands: []
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            callback({isError:false})
        }
    }
    Pods.PairPicker {
        id: picker
        api: bridge
        width: test.width
        popup.exit: Transition { PauseAnimation { duration: 100 } }
    }
    function report(ids, level) {
        bridge.state = {status:"ready", current:"one", device:{levels:[level, null, null]},
                        pairs:ids.map(id => ({id, name:id, connected:true}))}
    }
    function cleanup() {
        picker.popup.close()
        tryCompare(picker.popup, "visible", false)
    }
    function highlightSecond() {
        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(picker.popup, "opened", true)
        keyClick(Qt.Key_Down)
        compare(picker.highlightedIndex, 1)
    }
    function test_list_change_data() {
        return [{tag:"remove", ids:["one", "three"]},
                {tag:"insert", ids:["one", "new", "two", "three"]},
                {tag:"closing", ids:["one", "three", "two"]},
                {tag:"refresh", ids:["one", "two", "three"]}]
    }
    function test_list_change(data) {
        commands = []
        report(["one", "two", "three"], 90)
        highlightSecond()
        if (data.tag === "closing") picker.popup.close()
        report(data.ids, 89)
        const stillOpen = picker.popup.opened
        compare(commands, [])
        // Return can arrive while a closing popup still accepts keyboard events.
        keyClick(Qt.Key_Return)
        compare(stillOpen, data.tag === "refresh")
        if (data.tag !== "refresh") {
            compare(commands, [])
            tryCompare(picker.popup, "visible", false)
            highlightSecond()
            keyClick(Qt.Key_Return)
        }
        compare(commands, [["one", "select", data.ids[1]]])
    }
}
