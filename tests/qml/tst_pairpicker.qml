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
    property var delayed: null
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            if (test.delayed) test.delayed.push(callback)
            else callback({isError:false})
        }
    }
    // Qt Quick Test cannot mark a key event as a repeat.
    property bool repeating: false
    Pods.PairPicker {
        function isRepeat(event) { return test.repeating }
        id: picker
        api: bridge
        width: test.width
        popup.exit: Transition { PauseAnimation { duration: 100 } }
    }
    function report(ids, level, disconnected, revision) {
        bridge.state = {status:"ready", current:"one", revision, device:{levels:[level, null, null]},
                        pairs:ids.map(id => ({id, name:id, connected:id !== disconnected}))}
    }
    function cleanup() {
        repeating = false
        delayed = null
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
    function test_selection_stays_on_current_pair_while_browsing() {
        commands = []
        report(["one", "two"], 90)
        highlightSecond()
        const content = picker.popup.contentItem
        const list = content instanceof ListView ? content : content.contentItem
        tryVerify(() => !!list.itemAtIndex(1))
        const current = list.itemAtIndex(0)
        const next = list.itemAtIndex(1)
        verify(current.Accessible.selected && !next.Accessible.selected)
        verify(current.indicator?.visible && !next.indicator?.visible)
        verify(next.highlighted && !current.highlighted)
        keyClick(Qt.Key_Escape)
        tryCompare(picker.popup, "visible", false)
        compare(picker.currentIndex, 0)
        compare(commands, [])
    }

    function test_accessible_press() {
        commands = []
        report(["one", "two", "three"], 90)
        test.forceActiveFocus()
        picker.Accessible.pressAction()
        tryCompare(picker.popup, "opened", true, 1000)
        keyClick(Qt.Key_Escape)
        tryCompare(picker.popup, "visible", false, 1000)
        picker.Accessible.pressAction()
        tryCompare(picker.popup, "opened", true, 1000)
        const content = picker.popup.contentItem
        const list = content instanceof ListView ? content : content.contentItem
        tryVerify(() => !!list.itemAtIndex(2))
        list.itemAtIndex(2).Accessible.pressAction()
        compare(commands, [["one", "select", "three"]])
        verify(!picker.popup.opened)
    }
    function test_exit_data() {
        return [{tag:"escape"}, {tag:"outside"}, {tag:"click"}, {tag:"double"}]
    }
    function test_exit(data) {
        commands = []
        report(["one", "two"], 90)
        highlightSecond()
        const list = picker.popup.contentItem
        verify(waitForPolish(list))
        if (data.tag === "outside") mouseClick(test, 10, test.height - 10)
        else keyClick(data.tag === "double" ? Qt.Key_Return : Qt.Key_Escape)
        verify(!picker.popup.opened && picker.popup.visible)
        if (data.tag === "click") mouseClick(list, list.width / 2, list.height * 0.75)
        else keyClick(Qt.Key_Return)
        compare(commands, data.tag === "double" ? [["one", "select", "two"]] : [])
        compare(picker.currentIndex, 0)
        tryCompare(picker.popup, "visible", false)
        commands = []
        highlightSecond()
        if (data.tag === "click") {
            verify(waitForPolish(list))
            mouseClick(list, list.width / 2, list.height * 0.75)
        } else keyClick(Qt.Key_Return)
        compare(commands, [["one", "select", "two"]])
    }
    function test_held_arrow_data() {
        return [{tag:"switch"}, {tag:"restart"}, {tag:"focus"}, {tag:"refresh"}, {tag:"rename"}]
    }
    function test_held_arrow(data) {
        commands = []
        report(["one", "two", "three"], 90)
        bridge.state = Object.assign({}, bridge.state, {revision: 10})
        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(picker.popup, "opened", true)
        keyPress(Qt.Key_Down)
        compare(picker.highlightedIndex, 1)
        if (data.tag === "switch") bridge.state = Object.assign({}, bridge.state, {current:"two"})
        if (data.tag === "restart") bridge.state = Object.assign({}, bridge.state, {revision:1})
        if (data.tag === "focus") {
            test.forceActiveFocus()
            picker.forceActiveFocus()
        }
        const sameSession = data.tag === "refresh" || data.tag === "rename"
        if (sameSession) {
            const pairs = bridge.state.pairs.slice()
            if (data.tag === "rename") pairs[1] = Object.assign({}, pairs[1], {name:"New name"})
            bridge.state = Object.assign({}, bridge.state, {revision:11, pairs})
            verify(picker.popup.opened)
        } else tryCompare(picker.popup, "visible", false)
        repeating = true
        keyPress(Qt.Key_Down)
        repeating = false
        keyRelease(Qt.Key_Down)
        compare(commands, [])
        if (sameSession) compare(picker.highlightedIndex, 2)
        else {
            keyClick(Qt.Key_Down)
            compare(commands.length, 1)
        }
    }

    Item { id: afterPicker; activeFocusOnTab: true }
    function test_repeating_tab_moves_past_the_picker() {
        report(["one", "two"], 90)
        picker.forceActiveFocus(Qt.TabFocusReason)
        repeating = true
        keyClick(Qt.Key_Tab)
        verify(afterPicker.activeFocus)
    }

    function test_held_activation_data() {
        return [{tag:"space", key:Qt.Key_Space}, {tag:"return", key:Qt.Key_Return},
                {tag:"enter", key:Qt.Key_Enter}, {tag:"overlap", key:Qt.Key_Return, overlap:true},
                {tag:"select", key:Qt.Key_Select, overlap:true}]
    }
    function test_held_activation(data) {
        commands = []
        report(["one", "two"], 90)
        bridge.state = Object.assign({}, bridge.state, {revision:10})
        picker.forceActiveFocus(Qt.TabFocusReason)
        const selecting = data.key !== Qt.Key_Space
        if (selecting) highlightSecond()
        keyPress(data.key)
        verify(picker.pressed)
        bridge.state = Object.assign({}, bridge.state, {revision:1})
        tryCompare(picker.popup, "visible", false)
        // The user can reopen the picker while Return is still held.
        if (selecting) highlightSecond()
        if (data.overlap) keyPress(Qt.Key_Space)
        keyRelease(data.key)
        compare(commands, [])
        compare(picker.popup.opened, selecting)
        compare(picker.pressed, !!data.overlap)
        if (data.overlap) keyRelease(Qt.Key_Space)
        else keyClick(data.key)
        if (selecting) compare(commands, [["one", "select", "two"]])
        else tryCompare(picker.popup, "opened", true)
    }

    function test_selection_revision_data() {
        return [{tag: "reply first"}, {tag: "state first"}, {tag: "legacy"}, {tag: "rejected"}]
    }
    function test_selection_revision(data) {
        commands = []
        delayed = []
        const pairs = ["one", "two"]
        report(pairs, 90, undefined, 41)
        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Down)
        verify(!picker.enabled)
        if (data.tag === "state first") {
            report(pairs, 89, undefined, 43)
            verify(!picker.enabled)
        }
        if (data.tag === "rejected") delayed[0]({isError: true, error: {message: "Device changed"}})
        else delayed[0]({value: data.tag === "legacy" ? "ok" : "43"})
        if (data.tag === "reply first") {
            report(pairs, 89, undefined, 42)
            picker.Accessible.pressAction()
            verify(!picker.popup.visible)
            compare(picker.displayText, bridge.translate("Connecting to AirPods…"))
            report(pairs, 88, undefined, 44)
        }
        verify(picker.enabled)
        compare(commands, [["one", "select", "two"]])
    }

    function test_restart_during_selection() {
        commands = []
        delayed = []
        report(["one", "two"], 90)
        bridge.state = Object.assign({}, bridge.state, {revision: 10})
        highlightSecond()
        keyClick(Qt.Key_Return)
        tryCompare(picker.popup, "visible", false)
        verify(!picker.enabled)
        bridge.state = Object.assign({}, bridge.state, {revision: 11})
        verify(!picker.enabled)
        bridge.state = Object.assign({}, bridge.state, {revision: 1})
        verify(picker.enabled)
        highlightSecond()
        keyClick(Qt.Key_Return)
        compare(commands, [["one", "select", "two"], ["one", "select", "two"]])
        delayed[0]({isError:true, error:{message:"Session ended"}})
        verify(!picker.enabled)
        delayed[1]({isError:false, value:"2"})
        verify(!picker.enabled)
        bridge.state = Object.assign({}, bridge.state, {revision: 2, current: "two"})
        verify(picker.enabled)
        compare(picker.currentIndex, 1)
    }
    function test_session_change_data() {
        return [{tag:"switch"}, {tag:"reconnect"}, {tag:"disconnect-other"}, {tag:"restart"}]
    }
    function test_session_change(data) {
        commands = []
        report(["one", "two", "three"], 90)
        if (data.tag === "restart") bridge.state = Object.assign({}, bridge.state, {revision: 10})
        highlightSecond()
        if (data.tag === "switch") bridge.state = Object.assign({}, bridge.state, {current:"three"})
        else if (data.tag === "restart") bridge.state = Object.assign({}, bridge.state, {revision: 1})
        else if (data.tag === "disconnect-other") report(["one", "two", "three"], 90, "two")
        else {
            bridge.state = Object.assign({}, bridge.state, {status:"offline"})
            report(["one", "two", "three"], 90)
        }
        keyClick(Qt.Key_Return)
        compare(commands, [])
        compare(picker.currentIndex, data.tag === "switch" ? 2 : 0)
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

    function test_held_option_stays_with_its_session_data() {
        return [
            {tag: "same", commands: [["one", "select", "two"]]},
            {tag: "switch", current: "three", commands: []},
            {tag: "restart", revision: 1, commands: []},
            {tag: "list", ids: ["one", "three", "two"], commands: []}
        ]
    }
    function test_held_option_stays_with_its_session(data) {
        commands = []
        report(["one", "two", "three"], 90, undefined, 50)
        waitForRendering(picker, 150)
        mouseClick(picker)
        tryVerify(() => picker.popup.opened)
        const content = picker.popup.contentItem
        const list = content instanceof ListView ? content : content.contentItem
        tryVerify(() => !!list.itemAtIndex(1))
        const option = list.itemAtIndex(1)
        const point = option.mapToItem(test, option.width / 2, option.height / 2)
        mousePress(option)
        verify(option.pressed)
        if (data.ids) report(data.ids, 90, undefined, 51)
        else bridge.state = Object.assign({}, bridge.state, {
            current: data.current ?? "one",
            revision: data.revision ?? 51
        })
        if (!data.commands.length) tryCompare(picker.popup, "visible", false)
        mouseRelease(test, point.x, point.y)
        tryCompare(picker.popup, "visible", false)
        compare(commands, data.commands)
    }
}
