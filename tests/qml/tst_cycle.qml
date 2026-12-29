import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "Cycle"
    when: windowShown
    visible: true
    width: 380
    height: 750
    property var commands
    property var replies
    property var deliver

    Pods.Bridge {
        id: bridge
        function call(method, args, callback) {
            if (method === "Wait") {
                test.deliver = callback
                return
            }
            test.commands.push(args)
            test.replies.push(callback)
        }
    }
    Pods.Hardware { id: page; api: bridge; width: parent.width }

    function snapshot(revision, reading, options = {}) {
        tryVerify(() => !!deliver)
        const reply = deliver
        deliver = null
        const device = {
            model: {controls: ["cycle"]}, settings: {cycle: reading}, sent: {cycle: options.sent},
            pendingEdits: revision === undefined ? undefined : {cycle: options.pending}
        }
        reply({value: JSON.stringify({
            status: options.status ?? "ready", current: options.pair ?? "demo-0", revision,
            cycle_mask: options.mask ?? 14, savedControls: {cycle: options.saved}, device
        })})
    }

    function init() {
        commands = []
        replies = []
        snapshot(40, 6)
        waitForRendering(page, 100)
    }
    function cleanup() {
        page.visible = true
        snapshot(60, undefined, {status: "offline"})
    }

    function toggle(bit) { mouseClick(findChild(page, "cycle" + bit)) }
    function apply() { mouseClick(findChild(page, "applyCycle")) }
    function check(value, enabled, status = "") {
        for (const bit of [2, 4, 8])
            compare(findChild(page, "cycle" + bit).checked, !!(value & bit), "cycle bit " + bit)
        compare(findChild(page, "applyCycle").enabled, enabled, "Apply")
        compare(findChild(page, "cycleTitle").text, bridge.translate("Listening mode cycle") +
                (status ? " · " + bridge.translate(status) : ""))
    }

    function test_large_labels_in_narrow_panel() {
        snapshot(41, 6, {mask: 15})
        const options = [2, 4, 8, 1].map(bit => findChild(page, "cycle" + bit))
        const normal = options[0].font
        const wide = width
        try {
            width = 290
            for (const option of options) option.font.pixelSize = 22
            verify(waitForPolish(page.Window.window))
            for (const option of options) {
                const label = option.contentItem
                verify(!label.truncated && label.lineCount === 1, option.text)
                verify(label.paintedWidth <= label.width - label.leftPadding - label.rightPadding + 1, option.text)
                verify(option.x >= 0 && option.x + option.width <= page.width, option.text)
            }
        } finally {
            width = wide
            for (const option of options) option.font = normal
        }
    }

    function test_reply_before_snapshot() {
        toggle(8)
        apply()
        replies[0]({value: "42"})
        snapshot(41, 10, {saved: 14})
        check(14, false, "sent")
        snapshot(42, 10, {pending: {value: 14, state: "sent"}})
        check(14, false, "sent")
        snapshot(43, 10, {pending: {value: 14, state: "unconfirmed"}})
        check(14, false, "unconfirmed")
        snapshot(44, 12, {sent: 14, saved: 14})
        check(12, false)
        compare(commands, [["demo-0", "remember.cycle", "14"]])
    }

    function test_snapshot_before_reply() {
        snapshot(41, 6, {mask: 15})
        toggle(1)
        apply()
        snapshot(43, 10, {saved: 7})
        check(6, false)
        replies[0]({value: "42"})
        check(10, false)
    }

    function test_new_draft_survives_reply_and_readings() {
        toggle(8)
        apply()
        toggle(2)
        replies[0]({value: "41"})
        snapshot(41, 14)
        check(12, true)
        snapshot(42, 12)
        snapshot(43, 6)
        check(12, true)
        apply()
        compare(commands[1], ["demo-0", "remember.cycle", "12"])
    }

    function test_hide_discards_only_unapplied_edits() {
        toggle(8)
        apply()
        toggle(2)
        page.visible = false
        page.visible = true
        check(14, false)
        replies[0]({value: "41"})
        check(14, false, "sent")
        compare(commands.length, 1)
    }

    function test_rejection_after_matching_reading() {
        toggle(8)
        apply()
        snapshot(41, 14)
        replies[0]({isError: true, error: {message: "Service busy"}})
        check(14, true)
        apply()
        compare(commands[1], ["demo-0", "remember.cycle", "14"])
        replies[1]({value: "42"})
        check(14, false, "sent")
    }

    function test_rejected_second_apply_can_retry() {
        toggle(8)
        apply()
        replies[0]({value: "41"})
        toggle(2)
        apply()
        snapshot(41, 6, {pending: {value: 14, state: "sent"}})
        replies[1]({isError: true, error: {message: "Service busy"}})
        check(12, true, "sent")
        apply()
        compare(commands[2], ["demo-0", "remember.cycle", "12"])
        replies[2]({value: "42"})
        check(12, false, "sent")
        snapshot(42, 12)
        check(12, false)
    }

    function test_rapid_apply() {
        toggle(8)
        apply()
        apply()
        compare(commands.length, 1)
        toggle(8)
        apply()
        compare(commands[1], ["demo-0", "remember.cycle", "6"])
        replies[1]({value: "42"})
        replies[0]({value: "41"})
        snapshot(41, 14)
        check(6, false, "sent")
        apply()
        compare(commands.length, 2)
        snapshot(42, 6)
        check(6, false)
    }

    function test_draft_survives_off_permission_changes() {
        toggle(8)
        snapshot(41, 6, {mask: 15})
        check(14, true)
        const off = findChild(page, "cycle1")
        verify(off.visible && !off.checked)
        toggle(1)
        verify(off.checked)
        snapshot(42, 6)
        check(14, true)
        verify(!off.visible)
        snapshot(43, 6, {mask: 15})
        verify(!off.checked)
        compare(commands.length, 0)
        apply()
        compare(commands, [["demo-0", "remember.cycle", "14"]])
    }

    function test_reselect_unconfirmed_cycle() {
        snapshot(41, 6, {pending: {value: 14, state: "sent"}})
        toggle(8)
        toggle(8)
        check(14, false, "sent")
        snapshot(42, 6, {pending: {value: 14, state: "unconfirmed"}})
        check(14, true, "unconfirmed")
        compare(commands.length, 0)
        apply()
        apply()
        compare(commands, [["demo-0", "remember.cycle", "14"]])
        replies[0]({value: "43"})
        check(14, false, "sent")
    }

    function test_held_option_data() {
        return [{tag: "pair", pair: "demo-1", revision: 41},
                {tag: "reading", revision: 41, reading: 14},
                {tag: "restart", revision: 1},
                {tag: "keyboard", revision: 1, keyboard: true}]
    }

    function test_held_option(data) {
        const adaptive = findChild(page, "cycle8")
        adaptive.forceActiveFocus()
        if (data.keyboard) keyPress(Qt.Key_Space)
        else mousePress(adaptive)
        verify(adaptive.pressed)
        const reading = data.reading ?? 6
        snapshot(data.revision, reading, {pair: data.pair})
        if (data.keyboard) keyRelease(Qt.Key_Space)
        else mouseRelease(adaptive)
        check(reading, false)
        toggle(8)
        apply()
        compare(commands, [[bridge.current, "remember.cycle", reading === 6 ? "14" : "6"]])
    }

    function test_hidden_off_cannot_toggle_from_keyboard_data() {
        return [{tag: "held", held: true}, {tag: "focused", held: false}]
    }

    function test_hidden_off_cannot_toggle_from_keyboard(data) {
        snapshot(41, 6, {mask: 15})
        const off = findChild(page, "cycle1")
        off.forceActiveFocus()
        verify(off.activeFocus && !off.checked)
        if (data.held) keyPress(Qt.Key_Space)
        snapshot(42, 6)
        verify(!off.visible)
        if (data.held) keyRelease(Qt.Key_Space)
        else keyClick(Qt.Key_Space)
        snapshot(43, 6, {mask: 15})
        verify(!off.checked)
        check(6, false)
        compare(commands, [])
        toggle(1)
        verify(off.checked)
        check(7, true)
    }

    function test_held_apply_loses_off_permission_data() {
        return [{tag: "mouse", keyboard: false}, {tag: "keyboard", keyboard: true}]
    }

    function test_held_apply_loses_off_permission(data) {
        snapshot(41, 7, {mask: 15})
        toggle(8)
        verify(findChild(page, "cycle1").checked)
        const button = findChild(page, "applyCycle")
        button.forceActiveFocus()
        if (data.keyboard) keyPress(Qt.Key_Space)
        else mousePress(button)
        verify(button.pressed)
        snapshot(42, 7)
        if (data.keyboard) {
            keyRelease(Qt.Key_Space)
            keyClick(Qt.Key_Space)
        } else mouseRelease(button)
        compare(commands, [])
        check(14, true)
        apply()
        compare(commands, [["demo-0", "remember.cycle", "14"]])
    }

    function test_held_press_survives_unrelated_updates() {
        const adaptive = findChild(page, "cycle8")
        mousePress(adaptive)
        snapshot(41, 7, {mask: 15})
        mouseRelease(adaptive)
        const button = findChild(page, "applyCycle")
        mousePress(button)
        snapshot(42, 6, {mask: 15})
        mouseRelease(button)
        compare(commands, [["demo-0", "remember.cycle", "15"]])
    }

    function test_pair_switch() {
        toggle(8)
        apply()
        toggle(2)
        snapshot(42, undefined, {pair: "demo-1", sent: 14})
        check(6, false, "default")
        toggle(8)
        toggle(8)
        replies[0]({value: "41"})
        check(6, true, "default")
        apply()
        compare(commands[1], ["demo-1", "remember.cycle", "6"])
        replies[1]({value: "43"})
        check(6, false, "sent")
    }

    function test_reconnect() {
        toggle(8)
        apply()
        snapshot(42, undefined, {status: "offline"})
        snapshot(43, undefined, {saved: 12, pending: {value: 12, state: "sent"}})
        replies[0]({value: "41"})
        check(12, false, "sent")
        snapshot(44, undefined, {saved: 12, pending: {value: 12, state: "unconfirmed"}})
        check(12, false, "unconfirmed")
        compare(commands.length, 1)
    }

    function test_reset_data() {
        return [{tag: "restart", revision: 1}, {tag: "downgrade"}]
    }
    function test_reset(data) {
        toggle(8)
        apply()
        replies[0]({value: "42"})
        snapshot(data.revision, 6)
        check(6, false)
    }

    function test_legacy_service() {
        snapshot(undefined, 6)
        toggle(8)
        apply()
        replies[0]({value: "ok"})
        check(6, false)
        snapshot(undefined, 6, {sent: 14})
        check(14, false, "sent")
        tryVerify(() => findChild(page, "cycleTitle").text.endsWith(bridge.translate("unconfirmed")), 5500)
        check(14, false, "unconfirmed")
        compare(commands.length, 1)
        toggle(2)
        apply()
        compare(commands[1], ["demo-0", "remember.cycle", "12"])
    }
}
