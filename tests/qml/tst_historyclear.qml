import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "HistoryDeletion"
    width: 335
    height: 562
    visible: true
    when: windowShown
    ToggleBridge { id: bridge }
    Pods.History { id: page; api: bridge; x: 16; width: test.width - 32 }
    readonly property var saved: ({samples: [{at: 1700000000, levels: [86, 92, 64]}]})

    function report(changes = {}) {
        bridge.publish(test, Object.assign({status: "ready", current: "one", revision: 42,
            name: "Buds & <L>", history_enabled: true, history: saved}, changes))
        verify(waitForPolish(page.Window.window))
    }
    function init() {
        bridge.commands = []
        bridge.replies = []
        page.visible = true
        report()
    }
    function cleanup() {
        page.visible = false
        bridge.publish(test, {status: "offline"})
    }
    function ask(name = "clearHistory") {
        const button = findChild(page, name)
        page.forceActiveFocus()
        button.forceActiveFocus(Qt.TabFocusReason)
        verify(button.visualFocus)
        keyClick(Qt.Key_Space)
        const dialog = findChild(page, "confirmHistory")
        verify(!!dialog && dialog.visible, "Ask before deleting any readings")
        tryCompare(dialog, "opened", true)
        verify(findChild(dialog, "cancelHistory").visualFocus, "Show Cancel as the keyboard default")
        return dialog
    }

    function test_confirm_data() {
        return [
            {tag: "clear", command: ["one", "clearHistory", "1"]},
            {tag: "stop", toggle: true, command: ["one", "history", "0"]},
            {tag: "retry", unavailable: true, command: ["one", "clearHistory", "1"]},
            {tag: "restart saving", unavailable: true, toggle: true, command: ["one", "history", "1"]}
        ]
    }
    function test_confirm(data) {
        if (data.unavailable) report({history_enabled: false, history: {unavailable: true}})
        const toggle = findChild(page, "history")
        const action = data.toggle ? "history" : "clearHistory"
        const dialog = ask(action)
        compare(bridge.commands, [])
        compare(toggle.checked, !data.unavailable)
        const name = findChild(dialog, "historyPair")
        compare(name.text, "Buds & <L>")
        compare(name.textFormat, Text.PlainText)
        keyClick(Qt.Key_Escape)
        tryCompare(dialog, "visible", false)
        verify(findChild(page, action).visualFocus, "Restore keyboard focus after cancelling")
        compare(bridge.commands, [])
        ask(action)
        findChild(dialog, "eraseHistory").accessiblePressAction()
        tryCompare(dialog, "visible", false)
        compare(bridge.commands, [data.command])
        const enabled = data.toggle ? !!data.unavailable : !data.unavailable
        compare(toggle.checked, enabled)
        bridge.replies[0]({value: "44"})
        report({revision: 43, history_enabled: !data.unavailable, history: data.unavailable ? {unavailable: true} : saved})
        compare(toggle.checked, enabled)
        if (data.toggle) verify(!findChild(page, "clearHistory").enabled, "Wait for the published setting")
        report({revision: 44, history_enabled: enabled, history: {samples: []}})
        compare(toggle.checked, enabled)
        verify(!findChild(page, "clearHistory").visible)
        verify(toggle.visualFocus, "Keep keyboard focus on the remaining control")
    }

    function test_short_dialog_keeps_both_actions_visible() {
        const dialog = ask()
        try {
            dialog.height = dialog.implicitHeight - findChild(dialog, "historyPair").height
            verify(waitForPolish(page.Window.window))
            for (const id of ["cancelHistory", "eraseHistory"]) {
                const action = findChild(dialog, id)
                verify(action.mapToItem(dialog.contentItem, 0, action.height).y <= dialog.availableHeight)
            }
            const warning = findChild(dialog, "historyWarning")
            verify(warning.height > 0 && warning.height < warning.contentHeight)
            keyClick(Qt.Key_Down)
            tryVerify(() => warning.contentY > 0)
            compare(bridge.commands, [])
        } finally {
            dialog.height = undefined
            dialog.reject()
            tryCompare(dialog, "visible", false)
        }
    }

    property Transition fade: Transition { PauseAnimation { duration: 150 } }
    function test_closing_data() { return [{tag: "cancel"}, {tag: "accept"}] }
    function test_closing(data) {
        const dialog = ask()
        const exit = dialog.exit
        dialog.exit = fade
        const erase = findChild(dialog, "eraseHistory")
        try {
            mouseClick(data.tag === "accept" ? erase : findChild(dialog, "cancelHistory"))
            verify(dialog.visible && !dialog.opened)
            mouseClick(erase)
            tryCompare(dialog, "visible", false)
            compare(bridge.commands.length, data.tag === "accept" ? 1 : 0)
        } finally {
            dialog.exit = exit
        }
    }

    function test_invalidate_data() {
        return [{tag: "restart", change: {revision: 1}}, {tag: "switch", change: {current: "two"}},
                {tag: "close"}, {tag: "removed", change: {history: {samples: []}}},
                {tag: "off", change: {history_enabled: false, history: {unavailable: true}}}]
    }
    function test_invalidate(data) {
        const dialog = ask()
        const erase = findChild(dialog, "eraseHistory")
        erase.forceActiveFocus(Qt.TabFocusReason)
        keyPress(Qt.Key_Space)
        verify(erase.pressed)
        if (data.change) report(data.change)
        else page.visible = false
        keyRelease(Qt.Key_Space)
        tryCompare(dialog, "visible", false)
        compare(bridge.commands, [])
    }

    function test_rejected_change_cancels_the_opposite_confirmation() {
        const dialog = ask("history")
        mouseClick(findChild(dialog, "eraseHistory"))
        tryCompare(dialog, "visible", false)
        compare(bridge.commands, [["one", "history", "0"]])
        const clear = findChild(page, "clearHistory")
        verify(!clear.enabled, "Wait for the reply before offering to clear")
        ask("history")
        bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        verify(findChild(page, "history").checked)
        verify(clear.enabled)
        tryCompare(dialog, "visible", false, 500)
        compare(bridge.commands.length, 1)
    }

    function test_error_and_retry() {
        const dialog = ask()
        const erase = findChild(dialog, "eraseHistory")
        mouseClick(erase)
        tryCompare(dialog, "visible", false)
        bridge.replies[0]({isError: true, error: {message: "Battery history unavailable"}})
        compare(bridge.lastError, "Battery history unavailable")
        verify(findChild(page, "historyLevel0").visible)
        ask()
        mouseClick(erase)
        tryCompare(dialog, "visible", false)
        compare(bridge.commands.length, 2)
        bridge.replies[1]({value: "43"})
        report({revision: 43, history: {samples: []}})
        compare(bridge.lastError, "")
        verify(!findChild(page, "clearHistory").visible)
    }
}
