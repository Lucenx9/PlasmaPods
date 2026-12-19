import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "PendingSlider"
    when: windowShown
    width: 360
    height: 100
    visible: true
    property var commands: []

    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push({method, pair: args[0], key: args[1], amount: Number(args[2]), reply: callback})
        }
    }
    Pods.PairSlider {
        id: slider
        api: bridge
        width: test.width
        reportedValue: 50
        setting: "volume"
        inverted: setting === "level"
        live: setting === "chime"
    }

    function init() {
        commands = []
        bridge.state = {status: "ready", current: "demo-0"}
        slider.reportedValue = 50
        slider.restore()
        waitForRendering(slider, 100)
    }
    function cleanup() {
        bridge.state = {}
    }

    function test_report_during_drag_data() { return test_accessible_value_data() }

    function test_report_during_drag(data) {
        slider.setting = data.tag
        const x = slider.width * 0.8
        const y = slider.height / 2
        mousePress(slider, x, y)
        const position = slider.position
        verify(position > 0.7)
        slider.reportedValue = 15
        const duringDrag = slider.position
        mouseRelease(slider, x, y)
        compare(duringDrag, position)
        compare(commands.length, 1)
        const amount = Math.round(position * 100)
        compare(commands[0].amount, data.tag === "level" ? 100 - amount : amount)
        commands[0].reply({isError: true, error: {message: "Command failed"}})
        compare(slider.value, 15)
        slider.reportedValue = 0
        compare(slider.value, 0)
        compare(commands.length, 1)
    }

    function test_key_release_during_drag_data() {
        return [
            {tag: "switch", setting: "volume"},
            {tag: "reconnect", setting: "level"},
            {tag: "same-pair", setting: "chime"}
        ]
    }

    function test_key_release_during_drag(data) {
        slider.setting = data.setting
        slider.forceActiveFocus()
        const y = slider.height / 2
        mousePress(slider, slider.width * 0.8, y)
        keyClick(Qt.Key_Shift)
        const earlyCommands = commands.length
        if (data.tag === "switch") bridge.state = {status: "ready", current: "demo-1"}
        if (data.tag === "reconnect") {
            bridge.state = {}
            bridge.state = {status: "ready", current: "demo-0"}
        }
        mouseRelease(slider, slider.width * 0.25, y)
        compare(earlyCommands, 0)
        if (data.tag === "same-pair") {
            compare(commands.length, 1)
            verify(commands[0].amount < 30)
        } else {
            compare(commands, [])
            compare(slider.value, 50)
        }
    }

    function test_release_at_initial_value() {
        slider.setting = "level"
        const x = slider.width / 2
        const y = slider.height / 2
        const touch = touchEvent(slider)
        touch.press(0, slider, x, y).commit()
        touch.move(0, slider, slider.width * 0.8, y).commit()
        tryVerify(() => slider.position > 0.7)
        slider.reportedValue = 15
        touch.release(0, slider, x, y).commit()
        tryVerify(() => !slider.pressed)
        compare(slider.value, 50)
        compare(slider.position, 0.5)
        compare(commands.length, 1)
        compare(commands[0].amount, 50)
    }

    function test_keyboard_reversal() {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Left)
        compare(commands.length, 2)
        compare(commands[0].amount, 51)
        compare(commands[1].amount, 50)
    }

    function test_accessible_value_data() {
        return [{tag: "volume"}, {tag: "level"}, {tag: "chime"}]
    }

    function test_accessible_value(data) {
        slider.setting = data.tag
        // Qt's accessible value interface writes the property without a drag or moved().
        slider.value = 66
        compare(commands.length, 1)
        compare(commands[0].method, "SetFor")
        compare(commands[0].pair, "demo-0")
        compare(commands[0].key, data.tag)
        compare(commands[0].amount, data.tag === "level" ? 34 : 66)
        commands[0].reply({isError: false})
        slider.reportedValue = 66
        slider.reportedValue = 40
        compare(slider.value, 40)
        compare(commands.length, 1)
        slider.value = 0
        compare(commands[1].amount, data.tag === "level" ? 100 : 0)
        commands[1].reply({isError: true, error: {message: "Command failed"}})
        compare(slider.value, 40)
        compare(commands.length, 2)
    }

    function test_inactive_slider_ignores_value_writes() {
        slider.setting = "volume"
        try {
            slider.enabled = false
            slider.value = 25
            compare(slider.value, 50)
            slider.visible = false
            slider.enabled = true
            slider.value = 75
            compare(slider.value, 50)
            bridge.state = {}
            slider.visible = true
            slider.value = 0
            bridge.state = {status: "ready", current: "demo-1"}
            slider.reportedValue = 80
            compare(slider.value, 80)
            compare(commands.length, 0)
        } finally {
            slider.enabled = true
            slider.visible = true
        }
    }

    function test_held_arrow_data() {
        return [{tag:"switch", delta:1}, {tag:"reconnect", delta:-1}, {tag:"refresh", delta:1}]
    }

    function test_held_arrow(data) {
        slider.setting = "volume"
        const key = data.delta === 1 ? Qt.Key_Right : Qt.Key_Left
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyPress(key)
        // Qt Quick Test cannot set the auto-repeat flag on keyPress.
        slider.step(data.delta, true)
        compare(commands.length, 2)
        compare(commands[1].method, "SetFor")
        compare(commands[1].pair, "demo-0")
        if (data.tag === "reconnect") bridge.state = {}
        const pair = data.tag === "switch" ? "demo-1" : "demo-0"
        bridge.state = {status:"ready", current:pair}
        slider.step(data.delta, true)
        keyRelease(key)
        const count = data.tag === "refresh" ? 3 : 2
        compare(commands.length, count)
        keyClick(key)
        compare(commands.length, count + 1)
        compare(commands[count].method, "SetFor")
        compare(commands[count].pair, pair)
        compare(commands[count].amount, data.tag === "refresh" ? 54 : 50 + data.delta)
    }

    function test_intermediate_report_data() {
        return test_reverse_data().concat([
            {tag: "external", setting: "volume", replied: true, external: true},
            {tag: "expired", setting: "volume", replied: true, expired: true},
            {tag: "superseded", setting: "volume", rejected: true}
        ])
    }

    function test_intermediate_report(data) {
        slider.setting = data.setting
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        if (data.external) slider.reportedValue = 60
        commands[0].reply({isError: false})
        if (data.expired) wait(4400)
        if (data.rejected) {
            slider.reportedValue = 60
            keyClick(Qt.Key_Right)
            commands[1].reply({isError: true, error: {message: "Command failed"}})
            commands[2].reply({isError: false})
        }
        if (data.replied) commands[1].reply({isError: false})
        slider.reportedValue = 51
        // A report for the first key must not replace the latest target.
        const target = data.rejected ? 53 : 52
        compare(slider.value, target)
        keyClick(Qt.Key_Left)
        compare(commands[commands.length - 1].amount, data.setting === "level" ? 49 : target - 1)
    }

    function test_coalesced_reports_data() {
        return [
            {tag: "skip", key: Qt.Key_Right, report: 52, target: 53, external: 51},
            {tag: "reverse", key: Qt.Key_Left, report: 51, target: 51, external: 52},
            {tag: "reverse-then-reject", key: Qt.Key_Left, report: 51, target: 51, external: 52, reject: true}
        ]
    }

    function test_coalesced_reports(data) {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        keyClick(data.key)
        for (const command of commands) command.reply({isError: false})
        // Wait can skip earlier steps. A return to a skipped value is fresh.
        slider.reportedValue = data.report
        compare(slider.value, data.target)
        if (data.reject) keyClick(Qt.Key_Left)
        slider.reportedValue = data.external
        if (data.reject) {
            compare(commands[3].amount, 50)
            commands[3].reply({isError: true, error: {message: "Command failed"}})
        }
        keyClick(Qt.Key_Right)
        compare(commands.length, data.reject ? 5 : 4)
        compare(commands[commands.length - 1].amount, data.external + 1)
    }

    function test_volume_report_before_reversal_reply_data() {
        return [{tag: "rejected", reject: true}, {tag: "accepted"}, {tag: "late-reply", late: true}]
    }

    function test_volume_report_before_reversal_reply(data) {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Left)
        commands[0].reply({isError: false})
        commands[1].reply({isError: false})
        slider.reportedValue = 51
        if (!data.late) commands[2].reply({isError: !!data.reject, error: {message: "Command failed"}})
        if (!data.reject) {
            compare(slider.value, 51)
            // A fresh mixer change can reach Wait before or after the reply.
            slider.reportedValue = 52
            if (data.late) commands[2].reply({isError: false})
        }
        compare(slider.value, 52)
        keyClick(Qt.Key_Right)
        compare(commands[3].amount, 53)
    }

    function test_new_session_data() {
        return [{tag: "switch"}, {tag: "reconnect"}]
    }

    function test_new_session(data) {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        if (data.tag === "reconnect") bridge.state = {}
        const pair = data.tag === "switch" ? "demo-1" : "demo-0"
        bridge.state = {status: "ready", current: pair}
        compare(slider.value, 50)
        keyClick(Qt.Key_Left)
        compare(commands[2].method, "SetFor")
        compare(commands[2].pair, pair)
        commands[2].reply({isError: false})
        commands[1].reply({isError: false})
        slider.reportedValue = 51
        compare(slider.value, 51)
        compare(commands.length, 3)
    }

    function test_no_change_notification_data() {
        return [{tag: "accepted"}, {tag: "rejected-retry", retry: true}]
    }

    function test_no_change_notification(data) {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        commands[0].reply({isError: false})
        compare(slider.value, 51)
        if (data.retry) {
            wait(1800)
            keyClick(Qt.Key_Right)
            commands[1].reply({isError: true, error: {message: "Command failed"}})
            compare(slider.value, 51)
        }
        // A rejection must not restart the original four-second timer.
        tryCompare(slider, "value", 50, data.retry ? 3200 : 6000)
    }

    function test_rejected_reversal() {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Left)
        slider.reportedValue = 51
        commands[1].reply({isError: true, error: {message: "Command failed"}})
        commands[0].reply({isError: false})
        compare(slider.value, 51)
    }

    function test_retry_after_rejection_data() {
        return [
            {tag: "accepted", setting: "volume"},
            {tag: "late-reply", setting: "level", late: true},
            {tag: "both-rejected", setting: "chime", late: true, reject: true},
            {tag: "fresh-report", setting: "volume", external: true}
        ]
    }

    function test_retry_after_rejection(data) {
        slider.setting = data.setting
        mouseClick(slider, slider.width * 0.8, slider.height / 2)
        const first = slider.value
        verify(first > 70)
        if (!data.late) commands[0].reply({isError: false})
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        if (data.external) slider.reportedValue = 65
        const error = {isError: true, error: {message: "Command failed"}}
        commands[1].reply(error)
        compare(slider.value, data.external ? 65 : first)
        if (data.late) commands[0].reply(data.reject ? error : {isError: false})
        keyClick(Qt.Key_Right)
        const next = data.reject ? 51 : data.external ? 66 : first + 1
        compare(commands[2].amount, data.setting === "level" ? 100 - next : next)
    }

    function test_rejected_first_step() {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        commands[1].reply({isError: false})
        commands[0].reply({isError: true, error: {message: "Command failed"}})
        compare(slider.value, 52)
        // Model a rejection before the first step was applied.
        slider.reportedValue = 51
        compare(slider.value, 51)
    }

    function test_pair_change_clears_target() {
        slider.setting = "volume"
        mouseClick(slider, slider.width * 0.8, slider.height / 2)
        bridge.state = {status: "ready", current: "demo-1"}
        compare(slider.value, 50)
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        compare(commands[1].method, "SetFor")
        compare(commands[1].pair, "demo-1")
        compare(commands[1].amount, 51)
    }

    function test_reverse_data() {
        const rows = []
        for (const setting of ["volume", "level", "chime"]) {
            for (const replied of [false, true])
                rows.push({tag: setting + (replied ? "-accepted" : "-pending"), setting, replied})
        }
        return rows
    }
    function test_reverse(data) {
        slider.setting = data.setting
        const y = slider.height / 2
        mouseClick(slider, slider.width * 0.8, y)
        compare(commands.length, 1)
        compare(commands[0].key, data.setting)
        verify(commands[0].amount !== 50)
        if (data.replied) commands[0].reply({isError: false})
        // Wait() has not delivered the first state yet.
        mouseClick(slider, slider.width / 2, y)
        compare(commands.length, 2)
        compare(commands[1].amount, 50)
        if (!data.replied) commands[0].reply({isError: false})
        commands[1].reply({isError: false})
        slider.reportedValue = data.setting === "level" ? 100 - commands[0].amount : commands[0].amount
        compare(slider.value, 50)
        slider.reportedValue = commands[1].amount
        compare(slider.value, 50)
    }
}
