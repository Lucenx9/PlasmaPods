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
    property alias commands: bridge.commands
    property alias replies: bridge.replies

    ToggleBridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    Pods.QuickAction { id: conversation; api: bridge; mode: 0; title: "Conversation Awareness" }

    function report(changes = {}) {
        const model = {name: "Buds", number: "A3048", controls: ["conversation"]}
        const device = {model, pendingEdits: {}, levels: [], charging: [], settings: {conversation: 0}}
        const state = {revision: bridge.revision + 1, status: "ready", current: "demo-0", volume: 60, muted: false, pause: true, savedControls: {}}
        bridge.publish(test, Object.assign(state, changes, {device: Object.assign(device, changes.device)}))
    }

    function init() {
        commands = []
        replies = []
        report()
        waitForRendering(panel, 100)
    }

    function cleanup() {
        bridge.publish(test, {status: "offline"})
    }

    function test_reverse_data() {
        return [
            {tag: "pause", key: "pause", first: "0", last: "1"},
            {tag: "conversation", key: "remember.conversation", first: "1", last: "0"}
        ]
    }

    function test_reverse(data) {
        const button = findChild(panel, data.tag)
        mouseClick(button)
        compare(commands, [["demo-0", data.key, data.first]])
        replies[0]({value: "2"})
        // SetFor succeeded, but Wait has not delivered the first change yet.
        mouseClick(button)
        compare(commands[1], ["demo-0", data.key, data.last])
        replies[1]({value: "3"})
        report({pause: false, device: {settings: {conversation: 1}}})
        compare(button.enabledValue, data.last === "1")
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
        report({device: {pendingEdits: {conversation: {value: 1, state: "sent"}}}})
        verify(!button.enabledValue && !conversation.checked)
        replies[1]({value: "4"})
        replies[0]({value: "2"})
        report({device: {settings: {conversation: 1}}})
        verify(!button.enabledValue && !conversation.checked)
        compare(button.text, bridge.translate("Conversation Awareness"))
        report({device: {settings: {conversation: 1}, pendingEdits: {conversation: {value: 0, state: "sent"}}}})
        verify(!button.enabledValue && !conversation.checked)
        conversation.trigger()
        compare(commands[2], ["demo-0", "remember.conversation", "1"])
        replies[2]({isError: true, error: {message: "Command failed"}})
        verify(!button.enabledValue && !conversation.checked)
        compare(commands.length, 3)
    }

    function test_quick_action_labels_conversation_like_the_panel() {
        const button = findChild(panel, "conversation")
        report({device: {settings: {}}})
        verify(conversation.text.endsWith(" · " + bridge.translate("widget default")), conversation.text)
        compare(conversation.text, button.text)
        conversation.trigger()
        report({device: {settings: {}, pendingEdits: {conversation: {value: 1, state: "sent"}}}})
        replies[0]({value: "3"})
        compare(conversation.text, bridge.translate("Conversation Awareness"))
        compare(conversation.text, button.text)
    }

    function test_stop_hd_trial_data() {
        return [{tag: "stopMic"}, {tag: "settingsStopMic"}]
    }

    function test_stop_hd_trial(data) {
        report({hdMic: "active", hdMicTrial: {aac: true}, rememberedHD: "stereo"})
        panel.preferences = data.tag === "settingsStopMic"
        try {
            const stop = findChild(panel, data.tag)
            verify(stop.visible && stop.enabled)
            verify(stop.Accessible.description.endsWith(bridge.translate("Removes the HD input.")))
            compare(stop.Accessible.role, Accessible.Button)
            stop.Accessible.pressAction()
            compare(commands, [["demo-0", "tryHD", "0"]])
        } finally {
            panel.preferences = false
        }
    }

    function test_accessible_turn_off_hd() {
        report({hdMic: "active", hdMicMuted: true})
        const stop = findChild(panel, "stopMic")
        verify(stop.Accessible.name.includes(bridge.translate("Turn off HD")))
        verify(stop.Accessible.description.endsWith(bridge.translate("Removes the HD input.")))
        report({hdMic: "active", hdMicMuted: true, rememberedHD: "stereo"})
        const effect = bridge.translate("Removes the HD input and turns off automatic activation for these AirPods.")
        verify(stop.Accessible.description.endsWith(effect))
        stop.Accessible.pressAction()
        compare(commands, [["demo-0", "hdMic", "0"]])
        replies[0]({isError: true, error: {message: "Service busy"}})
        verify(stop.enabled && stop.visible)
        compare(findChild(panel, "commandError").text, bridge.translate("Service busy"))
        stop.Accessible.pressAction()
        compare(commands.length, 2)
        replies[1]({value: "5"})
        verify(stop.visible)
        report({hdMic: "off", revision: 5})
        verify(!stop.visible && !findChild(panel, "commandError").visible)
        stop.Accessible.pressAction()
        compare(commands.length, 2)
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

    function test_pause_after_coalesced_reversal_data() {
        return [{tag: "reply-first"}, {tag: "wait-first", waitFirst: true}, {tag: "late-off", late: true}]
    }

    function test_pause_after_coalesced_reversal(data) {
        const button = findChild(panel, "pause")
        report({revision: 41})
        mouseClick(button)
        if (!data.late) replies[0]({value: "42"})
        mouseClick(button)
        if (!data.waitFirst) replies[1]({value: "43"})
        // Wait coalesces Off and On into a single unchanged On value.
        report({revision: 43})
        if (data.waitFirst) replies[1]({value: "43"})
        verify(button.enabledValue)
        // Another client turns pause off after both commands settled.
        report({revision: 44, pause: false})
        verify(!button.enabledValue)
        if (data.late) replies[0]({value: "42"})
        mouseClick(button)
        compare(commands[2], ["demo-0", "pause", "1"])
    }

    function test_pause_earlier_snapshot_before_reversal_reply() {
        const button = findChild(panel, "pause")
        report({revision: 41})
        mouseClick(button)
        replies[0]({value: "42"})
        mouseClick(button)
        report({revision: 42, pause: false})
        verify(button.enabledValue)
        replies[1]({value: "43"})
        verify(button.enabledValue)
        report({revision: 43, pause: true})
        compare(bridge.autoPause.requests.length, 0)
        verify(button.enabledValue)
    }

    function test_repeated_target_data() {
        return [{tag: "revision"}, {tag: "legacy", legacy: true}]
    }

    function test_repeated_target(data) {
        const snapshot = (revision, fields = {}) => report(Object.assign({revision: data.legacy ? undefined : revision}, fields))
        snapshot(1)
        const button = findChild(panel, "pause")
        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        snapshot(2, {muted: true})
        keyClick(Qt.Key_Space)
        keyClick(Qt.Key_Space)
        compare(commands.map(args => args[2]), ["0", "1", "0"])
        snapshot(3, {pause: false})
        snapshot(4)
        verify(!button.enabledValue)
        snapshot(5, {pause: false})
        snapshot(6)
        if (!data.legacy) {
            for (let i = 0; i < 3; ++i) replies[i]({value: String(i + 3)})
        }
        verify(button.enabledValue)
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

    function test_missing_conversation_reading() {
        const button = findChild(panel, "conversation")
        mouseClick(button)
        replies[0]({value: "3"})
        report({device: {settings: {}}})
        verify(button.enabledValue && conversation.checked)
        compare(button.text, bridge.translate("Conversation Awareness"))
        report({revision: 4, device: {settings: {}, pendingEdits: {conversation: {value: 1, state: "unconfirmed"}}}})
        verify(button.enabledValue && conversation.checked)
        verify(button.text.endsWith(bridge.translate("unconfirmed")))
        compare(conversation.text, button.text)
        compare(commands.length, 1)
    }

    function test_conversation_reset_data() {
        return [{tag: "restart", revision: 1}, {tag: "downgrade"}, {tag: "reconnect", revision: 45}]
    }

    function test_conversation_reset(data) {
        const button = findChild(panel, "conversation")
        report({revision: 42})
        conversation.trigger()
        replies[0]({value: "43"})
        verify(button.enabledValue && conversation.checked)
        if (data.tag === "reconnect") bridge.publish(test, {status: "offline", current: "demo-0", revision: 44})
        report({revision: data.revision, device: {pendingEdits: data.revision ? {} : undefined}})
        verify(!button.enabledValue && !conversation.checked)
        compare(button.text, bridge.translate("Conversation Awareness"))
        compare(commands.length, 1)
    }

    function test_conversation_off_survives_missing_reports_per_pair() {
        const button = findChild(panel, "conversation")
        report({device: {settings: {conversation: 1}}})
        mouseClick(button)
        compare(commands, [["demo-0", "remember.conversation", "0"]])
        report({current: "demo-1", revision: 4, device: {settings: {conversation: 1}}})
        replies[0]({value: "3"})
        verify(button.enabledValue && conversation.checked)
        bridge.publish(test, {status: "offline", current: "demo-0"})
        report({savedControls: {conversation: 0}, device: {settings: {}}})
        verify(!button.enabledValue && !conversation.checked)
        verify(button.text.endsWith(bridge.translate("saved")))
        report({savedControls: {conversation: 0}, device: {settings: {conversation: 1}}})
        verify(button.enabledValue && conversation.checked)
        compare(commands.length, 1)
    }

    function test_hold_across_restart_data() {
        return [
            {tag: "mouse", mouse: true, pause: true},
            {tag: "keyboard", pause: true},
            {tag: "mouse and changed value", mouse: true, pause: false},
            {tag: "keyboard and changed value", pause: false}
        ]
    }

    function test_hold_across_restart(data) {
        const button = findChild(panel, "pause")
        report({revision: 42, pause: true})
        button.forceActiveFocus(Qt.TabFocusReason)
        if (data.mouse) mousePress(button)
        else keyPress(Qt.Key_Space)
        verify(button.pressed)
        report({revision: 1, pause: data.pause})
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        compare(commands, [])
    }

    function test_previous_service_error_data() {
        return [{tag: "rejected"}, {tag: "late", late: true}]
    }

    function test_previous_service_error(data) {
        const button = findChild(panel, "pause")
        report({revision: 42})
        mouseClick(button)
        const reject = () => replies[0]({isError: true, error: {message: "Could not save settings"}})
        if (!data.late) {
            reject()
            verify(bridge.failure.length > 0)
        }
        report({revision: 1})
        if (data.late) reject()
        compare(bridge.failure, "")
    }

    function test_new_session_data() {
        return [
            {tag: "switch", pair: "demo-1", revision: 43},
            {tag: "reconnect", pair: "demo-0", revision: 44},
            {tag: "restart", pair: "demo-0", revision: 1},
            {tag: "downgrade", pair: "demo-0"}
        ]
    }

    function test_new_session(data) {
        report({revision: 42})
        const button = findChild(panel, "pause")
        mouseClick(button)
        if (data.tag === "reconnect") report({status: "offline", revision: 43})
        report({current: data.pair, revision: data.revision})
        verify(button.enabledValue)
        mouseClick(button)
        compare(commands[1], [data.pair, "pause", "0"])
        replies[0]({isError: true, error: {message: "Device changed"}})
        verify(!button.enabledValue)
        replies[1]({isError: true, error: {message: "Command failed"}})
        verify(button.enabledValue)
        compare(commands.length, 2)
    }

    function test_reverse_conversation_from_widget_default_before_wait() {
        report({device: {settings: {}}})
        const button = findChild(panel, "conversation")
        conversation.trigger()
        compare(commands, [["demo-0", "remember.conversation", "1"]])
        replies[0]({value: String(bridge.revision + 2)})
        button.Accessible.toggleAction()
        verify(!findChild(button, "toggleOptions").visible)
        compare(commands, [["demo-0", "remember.conversation", "1"],
                           ["demo-0", "remember.conversation", "0"]])
    }

    function test_held_default_conversation_cancels_when_off_reading_arrives() {
        report({device: {settings: {}}})
        const button = findChild(panel, "conversation")
        verify(bridge.isDefault("conversation") && !button.enabledValue)
        mousePress(button)
        verify(button.pressed)
        report({device: {settings: {conversation: 0}}})
        mouseRelease(button)
        compare(commands, [])
    }
}
