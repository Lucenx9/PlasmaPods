import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "PanelToggles"
    when: windowShown
    width: 402
    height: 562
    visible: true
    property var commands: []
    property var replies: []

    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            test.replies.push(callback)
        }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    Pods.QuickAction { id: conversation; api: bridge; mode: 0; title: "Conversation Awareness" }

    function report(changes = {}) {
        const model = {name: "Buds", number: "A3048", controls: ["conversation"]}
        const device = {model, levels: [], charging: [], settings: {conversation: 0}}
        const state = {status: "ready", current: "demo-0", volume: 60, muted: false, pause: true, savedControls: {}}
        bridge.state = Object.assign(state, changes, {device: Object.assign(device, changes.device)})
    }

    function init() {
        commands = []
        replies = []
        report()
        waitForRendering(panel, 100)
    }

    function cleanup() {
        bridge.state = {}
    }

    function test_volume_after_output_loss_data() {
        return [{tag: "late-reply", volume: 20}, {tag: "zero", volume: 0, replyBeforeReturn: true}]
    }

    function test_volume_after_output_loss(data) {
        const slider = findChild(panel, "volume")
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        compare(commands, [["demo-0", "volume", "61"]])
        report({volume: null})
        verify(!slider.enabled)
        if (data.replyBeforeReturn) replies[0]({isError: false})
        report({volume: data.volume})
        compare(commands.length, 1)
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        compare(commands[1], ["demo-0", "volume", String(data.volume + 1)])
        if (!data.replyBeforeReturn) replies[0]({isError: false})
        compare(slider.value, data.volume + 1)
    }

    function test_volume_drag_data() {
        return [{tag: "lost", lost: true}, {tag: "continuous", lost: false}]
    }

    function test_volume_drag(data) {
        report({volume: 0})
        const slider = findChild(panel, "volume")
        const y = slider.height / 2
        mousePress(slider, slider.width / 2, y)
        mouseMove(slider, slider.width * 0.75, y)
        verify(slider.pressed && slider.position > 0.6)
        compare(commands.length, 0)
        if (data.lost) {
            report({volume: null})
            report({volume: 0})
        }
        mouseRelease(slider, slider.width * 0.75, y)
        if (data.lost) {
            compare(commands.length, 0)
            compare(slider.value, 0)
            compare(slider.position, 0)
        } else {
            verify(slider.value > 60)
            compare(commands, [["demo-0", "volume", String(slider.value)]])
        }
    }

    function test_mute_after_output_loss_data() {
        return [{tag: "mute", muted: false}, {tag: "unmute", muted: true}]
    }

    function test_mute_after_output_loss(data) {
        const button = findChild(panel, "mute")
        mouseClick(button)
        compare(commands, [["demo-0", "mute", "1"]])
        replies[0]({isError: false})
        report({volume: null})
        verify(!button.enabled)
        report({muted: data.muted})
        compare(commands.length, 1)
        mouseClick(button)
        compare(commands[1], ["demo-0", "mute", data.muted ? "0" : "1"])
    }

    function test_reverse_data() {
        return [
            {tag: "pause", key: "pause", first: "0", last: "1"},
            {tag: "mute", key: "mute", first: "1", last: "0"},
            {tag: "conversation", key: "remember.conversation", first: "1", last: "0"}
        ]
    }

    function test_reverse(data) {
        const button = findChild(panel, data.tag)
        mouseClick(button)
        compare(commands, [["demo-0", data.key, data.first]])
        replies[0]({isError: false})
        // SetFor succeeded, but Wait has not delivered the first change yet.
        mouseClick(button)
        compare(commands[1], ["demo-0", data.key, data.last])
        replies[1]({isError: false})
        report({pause: false, muted: true, device: {settings: {conversation: 1}}})
        if (data.tag === "mute") compare(button.Accessible.name, bridge.translate("Mute"))
        else compare(button.enabledValue, data.last === "1")
        report()
        mouseClick(button)
        compare(commands[2], ["demo-0", data.key, data.first])
    }

    function test_quick_action_and_panel_share_the_latest_choice() {
        const button = findChild(panel, "conversation")
        conversation.trigger()
        mouseClick(button)
        compare(commands, [["demo-0", "remember.conversation", "1"],
                           ["demo-0", "remember.conversation", "0"]])
        report({device: {sent: {conversation: 1}}})
        verify(!button.enabledValue && !conversation.checked)
        compare(bridge.settings.conversation, 1)
        replies[1]({isError: false})
        replies[0]({isError: false})
        report({device: {settings: {conversation: 1}}})
        verify(!button.enabledValue && !conversation.checked)
        report()
        report({device: {settings: {conversation: 1}}})
        verify(button.enabledValue && conversation.checked)
    }

    function test_quick_action_labels_conversation_like_the_panel() {
        const button = findChild(panel, "conversation")
        report({device: {settings: {}}})
        verify(conversation.text.endsWith(" · " + bridge.translate("widget default")), conversation.text)
        compare(conversation.text, button.text)
        conversation.trigger()
        report({device: {settings: {}, sent: {conversation: 1}}})
        verify(conversation.text.endsWith(" · " + bridge.translate("sent")), conversation.text)
        compare(conversation.text, button.text)
    }

    function test_accessible_toggle() {
        const button = findChild(panel, "pause")
        button.Accessible.toggleAction()
        compare(commands, [["demo-0", "pause", "0"]])
        verify(!button.Accessible.checked)
        replies[0]({isError: false})
        button.Accessible.toggleAction()
        compare(commands[1], ["demo-0", "pause", "1"])
        verify(button.Accessible.checked)
        panel.preferences = true
        verify(!button.visible)
        button.Accessible.toggleAction()
        compare(commands.length, 2)
    }

    function test_accessible_toggle_needs_explicit_choice_without_report() {
        report({device: {settings: {}}})
        const button = findChild(panel, "conversation")
        verify(bridge.isDefault("conversation"))
        button.Accessible.toggleAction()
        const menu = findChild(button, "toggleOptions")
        tryCompare(menu, "opened", true)
        compare(commands.length, 0)
        menu.close()
        tryCompare(menu, "visible", false)
    }

    function test_toggle_menu_returns_focus_data() {
        return [{tag: "keyboard", keyboard: true}, {tag: "pointer", keyboard: false}]
    }

    function test_toggle_menu_returns_focus(data) {
        report({device: {settings: {}}})
        const button = findChild(panel, "conversation")
        const menu = findChild(button, "toggleOptions")
        findChild(panel, "pause").forceActiveFocus(Qt.MouseFocusReason)
        if (data.keyboard) {
            button.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
        } else {
            mouseClick(button)
        }
        tryCompare(menu, "opened", true)
        // The menu opens below the toggle, not at the pointer.
        compare(menu.y, button.height)
        keyClick(Qt.Key_Escape)
        tryVerify(() => !menu.visible && button.activeFocus)
        compare(button.visualFocus, data.keyboard)
        compare(commands.length, 0)
    }

    function test_repeated_target() {
        const button = findChild(panel, "pause")
        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        report({muted: true})
        keyClick(Qt.Key_Space)
        keyClick(Qt.Key_Space)
        compare(commands.map(args => args[2]), ["0", "1", "0"])
        report({pause: false})
        report()
        verify(!button.enabledValue)
        report({pause: false})
        report()
        verify(button.enabledValue)
    }

    function test_rejected_reversal() {
        const button = findChild(panel, "mute")
        mouseClick(button)
        mouseClick(button)
        replies[1]({isError: true, error: {message: "Command failed"}})
        compare(button.Accessible.name, bridge.translate("Unmute"))
        replies[0]({isError: false})
        report({muted: true})
        report()
        compare(button.Accessible.name, bridge.translate("Mute"))
        compare(commands.length, 2)
    }

    function test_rejected_reversal_keeps_original_deadline() {
        const button = findChild(panel, "pause")
        mouseClick(button)
        replies[0]({isError: false})
        wait(1800)
        mouseClick(button)
        replies[1]({isError: true, error: {message: "Command failed"}})
        verify(!button.enabledValue)
        tryCompare(button, "enabledValue", true, 3200)
        mouseClick(button)
        compare(commands[2], ["demo-0", "pause", "0"])
    }

    function test_missing_report() {
        const button = findChild(panel, "conversation")
        mouseClick(button)
        replies[0]({isError: false})
        report({device: {settings: {}}})
        verify(button.enabledValue && conversation.checked)
        verify(button.text.endsWith(bridge.translate("sent")))
        tryCompare(button, "enabledValue", false, 5500)
        verify(button.text.endsWith(bridge.translate("widget default")))
        compare(commands.length, 1)
    }

    function test_conversation_off_survives_missing_reports_per_pair() {
        const button = findChild(panel, "conversation")
        report({device: {settings: {conversation: 1}}})
        mouseClick(button)
        compare(commands, [["demo-0", "remember.conversation", "0"]])
        report({current: "demo-1", device: {settings: {conversation: 1}}})
        replies[0]({isError: false})
        verify(button.enabledValue && conversation.checked)
        bridge.state = {status: "offline", current: "demo-0"}
        report({savedControls: {conversation: 0}, device: {settings: {}}})
        verify(!button.enabledValue && !conversation.checked)
        verify(button.text.endsWith(bridge.translate("saved")))
        report({savedControls: {conversation: 0}, device: {settings: {conversation: 1}}})
        verify(button.enabledValue && conversation.checked)
        compare(commands.length, 1)
    }

    function test_new_session_data() {
        return [{tag: "switch", pair: "demo-1"}, {tag: "reconnect", pair: "demo-0"}]
    }

    function test_new_session(data) {
        const button = findChild(panel, "pause")
        mouseClick(button)
        if (data.tag === "reconnect") bridge.state = {status: "offline", current: data.pair}
        report({current: data.pair})
        verify(button.enabledValue)
        mouseClick(button)
        compare(commands[1], [data.pair, "pause", "0"])
        replies[0]({isError: true, error: {message: "Device changed"}})
        verify(!button.enabledValue)
        replies[1]({isError: true, error: {message: "Command failed"}})
        verify(button.enabledValue)
        compare(commands.length, 2)
    }
}
