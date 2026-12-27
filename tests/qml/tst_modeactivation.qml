import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "ModeActivation"
    when: windowShown
    width: 402
    height: 562
    visible: true

    ToggleBridge { id: bridge }
    FocusScope {
        anchors.fill: parent
        Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    }
    FocusScope { Item { id: outside } }

    function report(revision, mode, current = "demo-0", extra = {}) {
        const model = {number: "A3048", controls: ["mode", "level"]}
        const device = {model, settings: {mode, level: 50}, levels: [], charging: [], pendingEdits: {}}
        if (!revision) delete device.pendingEdits
        bridge.publish(test, Object.assign({status: "ready", current, modes: [1, 2, 3, 4], device, revision}, extra))
    }

    function test_mouse_after_leaving_the_widget() {
        bridge.commands = []
        bridge.replies = []
        report(40, 4)
        const button = findChild(panel, "mode3")
        button.forceActiveFocus(Qt.TabFocusReason)
        verify(button.visualFocus)
        keyClick(Qt.Key_Space)
        verify(!button.enabled)
        outside.forceActiveFocus(Qt.MouseFocusReason)
        bridge.replies[0]({value: "41"})
        report(41, 3)
        verify(outside.activeFocus)
        report(42, 4)
        mouseClick(button)
        bridge.replies[1]({value: "43"})
        report(43, 3)
        verify(!button.visualFocus)
    }

    function test_external_mode_change_keeps_keyboard_focus() {
        report(40, 4)
        const button = findChild(panel, "mode3")
        button.forceActiveFocus(Qt.TabFocusReason)
        verify(button.visualFocus)
        report(41, 4, "demo-0", {pending: 2})
        verify(!button.enabled)
        report(42, 2)
        verify(button.enabled)
        verify(button.activeFocus)
        verify(button.visualFocus)
    }

    function test_focus_after_activation_data() {
        return [
            {tag: "confirmed"}, {tag: "rejected", reject: true},
            {tag: "mouse", mouse: true}, {tag: "moved", move: true},
            {tag: "pair switch", change: true}, {tag: "service restart", restart: true},
            {tag: "legacy reply before pending", legacy: true}, {tag: "sent", sent: true}
        ]
    }

    function test_focus_after_activation(data) {
        bridge.commands = []
        bridge.replies = []
        report(data.legacy ? undefined : 40, 4)
        const button = findChild(panel, "mode3")
        const other = findChild(panel, "preferences")
        tryVerify(() => button.visible && button.enabled && button.width > 0)
        if (data.mouse) {
            other.forceActiveFocus(Qt.MouseFocusReason)
            mouseClick(button)
        } else {
            findChild(panel, "mode4").forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
            verify(button.visualFocus)
            keyClick(Qt.Key_Space)
        }
        compare(bridge.commands, [["demo-0", "mode", "3"]])
        verify(!button.enabled)
        if (data.move) other.forceActiveFocus(Qt.TabFocusReason)
        if (data.change) report(41, 4, "demo-1")
        if (data.restart) report(1, 4)
        if (data.reject) bridge.replies[0]({isError: true, error: {message: "Command unavailable"}})
        else if (data.legacy) {
            bridge.replies[0]({value: "ok"})
            report(undefined, 4, "demo-0", {pending: 3})
            verify(!button.enabled)
            report(undefined, 3)
        } else {
            bridge.replies[0]({value: "42"})
            if (data.sent) {
                const device = Object.assign({}, bridge.state.device, {pendingEdits: {mode: {state: "sent", value: 3}}})
                report(42, 4, "demo-0", {device})
                verify(!button.enabled)
            }
            if (!data.change && !data.restart) report(43, 3)
        }
        tryVerify(() => button.enabled)
        if (data.move) verify(other.visualFocus)
        compare(button.visualFocus, !data.move && !data.mouse)
    }
}
