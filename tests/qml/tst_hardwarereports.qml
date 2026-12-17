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
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            callback({isError: false})
        }
    }
    Pods.Hardware { id: page; api: bridge; width: parent.width }

    function report(sent = {}, changes = {}, current = "demo-0") {
        const settings = {cycle: 6, optimized: 1, swipe: 1, chime: 60, press: 0, hold: 0, calls: 0, swipeInterval: 1}
        const model = {number: "A3063", controls: Object.keys(settings)}
        bridge.state = {status: "ready", current, cycle_mask: 14, savedControls: sent,
                        device: {model, sent, settings: Object.assign(settings, changes)}}
    }
    function init() {
        commands = []
        report()
        waitForRendering(page, 150)
    }
    function cleanup() { bridge.state = {} }

    function test_charge_limit() {
        const button = findChild(page, "optimized")
        verify(button.checked, "Qt reads the native checked property when accessibility starts")
        mouseClick(button)
        compare(commands, [["demo-0", "remember.optimized", "0"]])
        report({optimized: 0})
        verify(!button.enabledValue)
        report()
        verify(button.enabledValue, "A fresh report can repeat the previous value")
        compare(button.text, bridge.translate("Optimized charge limit"))
        report({}, {optimized: undefined})
        verify(!button.visible)
        compare(commands.length, 1)
    }

    function test_cycle_data() {
        return [{tag: "same", value: 6}, {tag: "different", value: 10}, {tag: "new-draft", value: 6, edit: true}]
    }
    function test_cycle(data) {
        const adaptive = findChild(page, "cycle8")
        const apply = findChild(page, "applyCycle")
        mouseClick(adaptive)
        mouseClick(apply)
        compare(commands, [["demo-0", "remember.cycle", "14"]])
        report({cycle: 14})
        verify(adaptive.checked)
        if (data.edit) mouseClick(findChild(page, "cycle2"))
        report({}, {cycle: data.value})
        const expected = data.edit ? 12 : data.value
        for (const bit of [2, 4, 8])
            compare(findChild(page, "cycle" + bit).checked, !!(expected & bit), "cycle bit " + bit)
        compare(apply.enabled, !!data.edit)
        compare(commands.length, 1)
    }

    function test_call_action_before_state_update() {
        const field = findChild(page, "calls")
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        compare(commands, [["demo-0", "remember.calls", "1"]])
        compare(field.currentIndex, 1)
        const hint = field.parent.children.find(item => item.visible && item.text === bridge.translate("Press twice to mute or unmute."))
        verify(!!hint)
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
        report({calls: 1})
        report()
        compare(field.currentIndex, 0)
        compare(hint.text, bridge.translate("Press twice to end the call."))
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
    }

    function test_restored_controls_wait_for_reports() {
        const sent = {cycle: 14, optimized: 0, swipe: 0, chime: 0, press: 1, hold: 2, calls: 1, swipeInterval: 3}
        function labels() {
            return [findChild(page, "cycleTitle").text, findChild(page, "toneTitle").text,
                    findChild(page, "optimized").text, findChild(page, "swipe").text,
                    ...["press", "hold", "calls", "swipeInterval"].map(key => findChild(page, key).Accessible.name)]
        }
        function marked(status) {
            return labels().every(label => label.endsWith(" · " + bridge.translate(status)))
        }
        report(sent)
        verify(marked("sent"))
        tryVerify(() => marked("unconfirmed"), 5500)
        report(sent)
        verify(marked("unconfirmed"))
        report(sent, {}, "demo-1")
        verify(marked("sent"))
        bridge.state = {status: "offline", current: "demo-1"}
        report()
        verify(labels().every(label => !label.includes(" · ")))
        compare(commands, [])
    }
}
