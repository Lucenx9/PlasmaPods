import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "HardwareReports"
    when: windowShown
    width: 380
    height: 900
    visible: true
    property var commands: []
    property var delayedReply
    property bool delay: false
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            if (test.delay) test.delayedReply = callback
            else callback({isError: false})
        }
    }
    Pods.Hardware { id: page; api: bridge; width: parent.width }

    function report(sent = {}, changes = {}, current = "demo-0", savedControls = sent, pendingEdits = {}, revision = 1) {
        const settings = {cycle: 6, swipe: 1, chime: 60, press: 0, hold: 0, calls: 0, swipeInterval: 1}
        const model = {number: "A3063", controls: Object.keys(settings)}
        Object.assign(settings, changes)
        for (const key of Object.keys(settings)) if (settings[key] === undefined) delete settings[key]
        bridge.state = {status: "ready", current, revision, cycle_mask: 14, savedControls,
                        device: {model, sent, pendingEdits, settings}}
    }
    function init() {
        delay = false
        commands = []
        report()
        waitForRendering(page, 150)
    }
    function cleanup() { bridge.state = {} }

    function test_call_action_before_state_update() {
        delay = true
        const field = findChild(page, "calls")
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        delayedReply({isError: false, value: "2"})
        compare(commands, [["demo-0", "remember.calls", "1"]])
        compare(field.currentIndex, 1)
        const hint = findChild(page, "doublePressAction")
        verify(hint.visible)
        compare(hint.text, bridge.translate("Press twice to mute or unmute."))
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
        report({}, {}, "demo-0", {calls: 1}, {calls: {value: 1, state: "sent"}}, 2)
        compare(field.currentIndex, 1)
        report({}, {}, "demo-0", {calls: 1}, {}, 3)
        compare(field.currentIndex, 0)
        compare(hint.text, bridge.translate("Press twice to end the call."))
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
    }

    // A custom name replaces the selected text that Qt exposes to screen readers.
    function test_pickers_describe_their_choice() {
        const field = findChild(page, "calls")
        compare(field.Accessible.description, bridge.translate("Mute/unmute"))
        report({}, {calls: 1})
        compare(field.Accessible.description, bridge.translate("End call"))
    }

    function test_pickers_work_from_assistive_tools() {
        const field = findChild(page, "press")
        for (const blocked of ["enabled", "visible"]) {
            field[blocked] = false
            field.Accessible.pressAction()
            verify(!field.popup.visible, blocked)
            field[blocked] = true
        }
        field.Accessible.pressAction()
        tryCompare(field.popup, "opened", true, 1000)
        const content = field.popup.contentItem
        const list = content instanceof ListView ? content : content.contentItem
        tryVerify(() => !!list.itemAtIndex(2))
        list.itemAtIndex(2).Accessible.pressAction()
        compare(commands, [["demo-0", "remember.press", "2"]])
        tryCompare(field.popup, "visible", false, 1000)
    }

    function test_picker_intermediate_reading_and_rejected_follow_up() {
        delay = true
        const field = findChild(page, "press")
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        delayedReply({isError: false, value: "3"})
        report({}, {press: 0}, "demo-0", {}, {}, 2)
        keyClick(Qt.Key_Down)
        compare(commands.map(args => args[2]), ["1", "2"])
        delayedReply({isError: true, error: {message: "Service busy"}})
        compare(field.currentIndex, 1)
        report({}, {press: 0}, "demo-0", {press: 1}, {}, 3)
        compare(field.currentIndex, 0)
    }

    function test_picker_switch_with_identical_readings() {
        delay = true
        const field = findChild(page, "press")
        field.activated(1)
        delayedReply({isError: false, value: "2"})
        compare(field.currentIndex, 1)
        report({}, {press: 0}, "demo-1", {}, {}, 3)
        compare(field.currentIndex, 0)
    }

    function test_picker_retry_after_expiry() {
        delay = true
        const field = findChild(page, "press")
        const expired = {press: {value: 1, state: "unconfirmed"}}
        report({}, {}, "demo-0", {press: 1}, expired, 2)
        field.activated(field.currentIndex)
        delayedReply({isError: false, value: "3"})
        compare(field.Accessible.name, bridge.translate("Press speed"))
        report({}, {}, "demo-0", {press: 1}, {press: {value: 1, state: "sent"}}, 3)
        field.activated(2)
        report({}, {}, "demo-0", {press: 1}, expired, 4)
        compare(field.currentIndex, 2)
        delayedReply({isError: true, error: {message: "Could not send command"}})
        compare(field.currentIndex, 1)
        verify(field.Accessible.name.endsWith(bridge.translate("unconfirmed")))
        compare(commands.map(args => args[2]), ["1", "2"])
    }

    function test_picker_until_reply() {
        delay = true
        const field = findChild(page, "swipeInterval")
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        const firstReply = delayedReply
        keyClick(Qt.Key_Down)
        compare(field.currentIndex, 2)
        compare(commands.map(args => args[2]), ["2", "3"])
        // Wait can skip both writes and deliver a repeated Reading before either reply.
        report({}, {swipeInterval: 2}, "demo-0", {swipeInterval: 3}, {}, 4)
        firstReply({isError: false, value: "2"})
        compare(field.currentIndex, 2)
        delayedReply({isError: false, value: "3"})
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Swipe interval"))
        keyClick(Qt.Key_Down)
        compare(commands[2], ["demo-0", "remember.swipeInterval", "3"])
    }

    function test_picker_out_of_order_data() {
        return [{tag: "accepted", accepted: true}, {tag: "rejected", accepted: false}]
    }
    function test_picker_out_of_order(data) {
        delay = true
        const field = findChild(page, "press")
        field.activated(1)
        const firstReply = delayedReply
        field.activated(2)
        // The second reply can arrive while the first call is still in flight.
        delayedReply(data.accepted ? {isError: false, value: "3"}
                                   : {isError: true, error: {message: "Command failed"}})
        const chosen = data.accepted ? 2 : 1
        compare(field.currentIndex, chosen)
        firstReply({isError: false, value: "2"})
        compare(field.currentIndex, chosen)
        compare(field.Accessible.name, bridge.translate("Press speed"))
        report({}, {}, "demo-0", {press: 1}, {press: {value: 1, state: "sent"}}, 2)
        compare(field.currentIndex, chosen)
        report({}, {press: 0}, "demo-0", {press: chosen}, {}, data.accepted ? 4 : 3)
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Press speed"))
    }

    function test_picker_error() {
        delay = true
        const field = findChild(page, "press")
        report({}, {}, "demo-0", {press: 1}, {press: {value: 1, state: "sent"}})
        field.activated(2)
        compare(field.currentIndex, 2)
        report({}, {}, "demo-0", {press: 1}, {press: {value: 1, state: "unconfirmed"}})
        compare(field.currentIndex, 2)
        delayedReply({isError: true, error: {message: "Service busy"}})
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Press speed") + " · " + bridge.translate("unconfirmed"))
        compare(commands.length, 1)
    }

    function test_picker_reversal() {
        delay = true
        const field = findChild(page, "calls")
        const hint = findChild(page, "doublePressAction")
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        verify(hint.visible)
        compare(hint.text, bridge.translate("Press twice to mute or unmute."))
        delayedReply({isError: false, value: "2"})
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
        keyClick(Qt.Key_Up)
        delayedReply({isError: false, value: "3"})
        report({}, {}, "demo-0", {calls: 1}, {calls: {value: 1, state: "sent"}}, 2)
        compare(field.currentIndex, 0)
        report({}, {}, "demo-0", {calls: 0}, {calls: {value: 0, state: "sent"}}, 3)
        compare(field.currentIndex, 0)
        compare(hint.text, bridge.translate("Press twice to end the call."))
        report({calls: 0}, {calls: 1}, "demo-0", {calls: 0}, {}, 4)
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
        compare(commands, [["demo-0", "remember.calls", "1"], ["demo-0", "remember.calls", "0"]])
    }

    function test_picker_without_revision_or_pending_edits() {
        delay = true
        const field = findChild(page, "press")
        const model = {controls: ["press"]}
        function snapshot(settings, sent = {}) {
            bridge.state = {status: "ready", current: "demo-0", savedControls: {press: 0},
                            device: {model, settings, sent}}
        }
        snapshot({press: 1})
        field.activated(2)
        snapshot({press: 1})
        compare(field.currentIndex, 2)
        delayedReply({isError: false, value: "ok"})
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Press speed"))
        snapshot({press: 1}, {press: 2})
        compare(field.currentIndex, 2)
        compare(field.Accessible.name, bridge.translate("Press speed"))
        tryVerify(() => field.Accessible.name.endsWith(bridge.translate("unconfirmed")), 5500)
        field.forceActiveFocus()
        keyClick(Qt.Key_Up)
        compare(commands, [["demo-0", "remember.press", "2"], ["demo-0", "remember.press", "1"]])
        delayedReply({isError: false, value: "ok"})
        snapshot({})
        compare(field.currentIndex, 0)
        verify(field.Accessible.name.endsWith(bridge.translate("saved")))
        compare(commands.length, 2)
    }

    Component { id: lazyPage; Pods.Hardware {} }
    Component { id: preferences; Pods.Preferences { visible: false } }

    function test_picker_opened_after_legacy_write() {
        const menu = createTemporaryObject(preferences, test, {api: bridge})
        bridge.state = {status: "ready", current: "demo-0", device: {
            model: {name: "AirPods", controls: ["press"]}, settings: {press: 1}, sent: {press: 2}}}
        const popup = createTemporaryObject(lazyPage, test, {api: bridge})
        const field = findChild(popup, "press")
        compare(field.currentIndex, 2)
        compare(field.Accessible.name, bridge.translate("Press speed"))
        tryVerify(() => field.Accessible.name.endsWith(bridge.translate("unconfirmed")), 5500)
        compare(field.currentIndex, 2)
        // Opening settings must not restart the old service's confirmation window.
        menu.visible = true
        findChild(menu, "openHardware").clicked()
        compare(findChild(menu, "press").Accessible.name, field.Accessible.name)
        compare(commands.length, 0)
    }

    function test_picker_empty_pending_edits_overrides_sent() {
        report({press: 2}, {press: 1})
        const field = findChild(page, "press")
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Press speed"))
        compare(commands.length, 0)
    }

    function test_picker_default_and_saved() {
        delay = true
        const field = findChild(page, "press")
        report({}, {press: undefined})
        compare(field.currentIndex, 0)
        verify(field.Accessible.name.endsWith(bridge.translate("widget default")))
        field.activated(0)
        compare(commands, [["demo-0", "remember.press", "0"]])
        compare(field.Accessible.name, bridge.translate("Press speed"))
        delayedReply({isError: false, value: "2"})
        compare(field.Accessible.name, bridge.translate("Press speed"))
        report({}, {press: undefined}, "demo-0", {press: 0}, {}, 2)
        verify(field.Accessible.name.endsWith(bridge.translate("saved")))
        report({}, {press: 0}, "demo-0", {press: 0}, {}, 3)
        compare(field.Accessible.name, bridge.translate("Press speed"))
    }

    function test_picker_restart_on_same_pair() {
        delay = true
        report({}, {}, "demo-0", {}, {}, 40)
        const field = findChild(page, "press")
        field.activated(1)
        delayedReply({isError: false, value: "41"})
        field.activated(2)
        compare(field.currentIndex, 2)
        report({}, {}, "demo-0", {}, {}, 1)
        compare(field.currentIndex, 0)
        delayedReply({isError: false, value: "42"})
        compare(field.currentIndex, 0)
        compare(commands.length, 2)
    }

    function test_picker_reconnect() {
        delay = true
        const field = findChild(page, "hold")
        field.activated(2)
        const oldReply = delayedReply
        report({}, {hold: 1}, "demo-1", {}, {}, 2)
        compare(field.currentIndex, 1)
        field.activated(0)
        oldReply({isError: true, error: {message: "Device changed"}})
        compare(field.currentIndex, 0)
        bridge.state = {status: "offline", current: "demo-1", revision: 4}
        const missing = {hold: undefined}
        report({}, missing, "demo-1", {hold: 2}, {hold: {value: 2, state: "sent"}}, 5)
        delayedReply({isError: false, value: "3"})
        compare(field.currentIndex, 2)
        compare(field.Accessible.name, bridge.translate("Press and hold duration"))
        report({}, missing, "demo-1", {hold: 2}, {hold: {value: 2, state: "unconfirmed"}}, 6)
        compare(field.currentIndex, 2)
        verify(field.Accessible.name.endsWith(bridge.translate("unconfirmed")))
        compare(commands.length, 2)
    }

    function test_a_held_option_stays_with_its_session_data() {
        return [{tag: "same", commands: [["demo-0", "remember.press", "1"]]},
                {tag: "switch", current: "demo-1", commands: []},
                {tag: "restart", revision: 1, commands: []}]
    }
    function test_a_held_option_stays_with_its_session(data) {
        report({}, {}, "demo-0", {}, {}, 50)
        const field = findChild(page, "press")
        waitForRendering(page, 150)
        mouseClick(field)
        tryVerify(() => field.popup.opened)
        const content = field.popup.contentItem
        const option = (content.itemAtIndex ? content : content.contentItem).itemAtIndex(1)
        const point = option.mapToItem(page, option.width / 2, option.height / 2)
        mousePress(option)
        verify(option.pressed)
        report({}, {}, data.current ?? "demo-0", {}, {}, data.revision ?? 51)
        // Wait until the popup has faded out. Qt can still activate its options.
        if (!data.commands.length) tryVerify(() => !field.popup.visible)
        mouseRelease(page, point.x, point.y)
        tryVerify(() => !field.popup.visible)
        compare(commands, data.commands)
    }
}
