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
            test.commands.push({key: args[1], amount: Number(args[2]), reply: callback})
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

    function test_keyboard_reversal() {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Left)
        compare(commands.length, 2)
        compare(commands[0].amount, 51)
        compare(commands[1].amount, 50)
    }

    function test_intermediate_report() {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        commands[0].reply({isError: false})
        slider.reportedValue = 51
        // A report for the first key must not replace the second key's target.
        keyClick(Qt.Key_Left)
        compare(commands[2].amount, 51)
    }

    function test_no_change_notification() {
        slider.setting = "volume"
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
        commands[0].reply({isError: false})
        compare(slider.value, 51)
        tryCompare(slider, "value", 50, 6000)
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

    function test_pair_change_clears_target() {
        slider.setting = "volume"
        mouseClick(slider, slider.width * 0.8, slider.height / 2)
        bridge.state = {status: "ready", current: "demo-1"}
        compare(slider.value, 50)
        slider.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Right)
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
        slider.reportedValue = commands[1].amount
        compare(slider.value, 50)
    }
}
