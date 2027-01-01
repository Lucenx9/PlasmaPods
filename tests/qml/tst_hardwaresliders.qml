import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "HardwareSliders"
    when: windowShown
    width: 380
    height: 900
    visible: true
    property var commands: []
    property var deliver
    property string setting
    readonly property bool level: setting === "level"
    // AirPods ignore a tone volume below 15.
    readonly property int lowest: level ? 0 : 15
    readonly property int initial: level ? 50 : 80
    readonly property var slider: level ? findChild(listening, "noiseAllowed") : findChild(hardware, "chime")

    Pods.Bridge {
        id: bridge
        function call(method, args, callback) {
            if (method === "Wait") test.deliver = callback
            else test.commands.push({method, args, reply: callback})
        }
    }
    Pods.Listening { id: listening; api: bridge; width: test.width; visible: test.level }
    Pods.Hardware { id: hardware; api: bridge; width: test.width; visible: !test.level }

    function rows() { return [{tag: "level"}, {tag: "chime"}] }
    function publish(state) {
        tryVerify(() => !!deliver)
        const reply = deliver
        deliver = null
        reply({value: JSON.stringify(state)})
    }
    function snapshot(revision, amount, edit = null, pair = "demo-0", sent = {}) {
        const settings = {mode: 4}
        if (amount !== undefined) settings[setting] = amount
        const device = {model: {controls: ["level", "chime"]}, settings, sent}
        if (revision !== undefined)
            device.pendingEdits = edit ? {[setting]: edit} : {}
        publish({status: "ready", current: pair, revision, device, restore: level, savedControls: {}})
    }
    function start(data, legacy = false) {
        setting = data.tag
        commands = []
        snapshot(legacy ? undefined : 10, 50)
        verify(waitForPolish(test.Window.window))
        verify(slider.visible)
        compare(slider.value, 50)
        slider.forceActiveFocus()
    }
    function cleanup() { publish({status: "offline"}) }
    function check(amount, status = "") {
        compare(slider.value, amount)
        const title = bridge.translate(level ? "Adaptive noise reduction" : "Tone volume")
        const label = status ? title + " · " + bridge.translate(status) : title
        if (level) {
            const feedback = findChild(listening, "listeningFeedback")
            compare(feedback.visible, !!status, feedback.text)
            compare(feedback.text, status ? label : "")
        } else {
            compare(findChild(hardware, "toneTitle").text, label)
            compare(findChild(hardware, "chimePercent").text, amount + "%")
        }
        compare(slider.Accessible.name, label)
    }
    function reject(index) {
        commands[index].reply({isError: true, error: {message: "Command failed"}})
    }

    function test_reply_first_data() { return rows() }
    function test_reply_first(data) {
        start(data)
        slider.value = 66
        compare(commands[0].method, "SetFor")
        compare(commands[0].args, ["demo-0", "remember." + setting, "66"])
        check(66)
        commands[0].reply({value: "12"})
        snapshot(11, 55)
        check(66)
        keyClick(Qt.Key_Right)
        compare(commands[1].args[2], "67")
        reject(1)
        check(66)
        // An immediate Reading can be in the replied revision itself.
        // A pinned level has no saved choice to signal confirmation.
        snapshot(12, 66)
        check(66)
        slider.value = 0
        compare(commands[2].args[2], String(lowest))
        reject(2)
        check(66)
        compare(commands.length, 3)
    }

    function test_rounded_reading_before_reply_data() { return rows() }
    function test_rounded_reading_before_reply(data) {
        start(data)
        slider.value = 66
        snapshot(12, 65)
        compare(slider.value, 66)
        commands[0].reply({value: "11"})
        check(65)
        compare(commands.length, 1)
    }

    function test_reversal_and_repeat_data() { return rows() }
    function test_reversal_and_repeat(data) {
        start(data)
        keyPress(Qt.Key_Right)
        commands[0].reply({value: "11"})
        slider.step(1, true)
        keyRelease(Qt.Key_Right)
        keyPress(Qt.Key_Left)
        commands[2].reply({value: "13"})
        snapshot(12, 52)
        commands[1].reply({value: "12"})
        check(51)
        snapshot(13, 52, {value: 51, state: "sent"})
        slider.step(-1, true)
        keyRelease(Qt.Key_Left)
        compare(commands.map(c => Number(c.args[2])), [51, 52, 51, 50])
        reject(3)
        check(51)
        snapshot(14, 51)
        check(51)
    }

    function test_held_key_waits_for_replies_data() { return rows() }
    function test_held_key_waits_for_replies(data) {
        start(data)
        keyPress(Qt.Key_Right)
        for (let i = 0; i < 20; i++) slider.step(1, true)
        compare(slider.value, 52)
        reject(0)
        slider.step(1, true)
        keyRelease(Qt.Key_Right)
        compare(commands.map(c => Number(c.args[2])), [51, 52, 53])
    }

    function test_sessions_data() { return rows() }
    function test_sessions(data) {
        start(data)
        keyClick(Qt.Key_Right)
        commands[0].reply({value: "11"})
        snapshot(12, 40, null, "demo-1")
        slider.step(1, true)
        check(40)
        keyClick(Qt.Key_Left)
        compare(commands[1].args[0], "demo-1")
        publish({status: "offline", current: "demo-1", revision: 14})
        snapshot(15, undefined, {value: lowest, state: "sent"}, "demo-1")
        commands[1].reply({value: "13"})
        check(lowest)
        snapshot(16, undefined, {value: lowest, state: "unconfirmed"}, "demo-1")
        check(lowest)
        snapshot(17, 35, null, "demo-1", {[setting]: 99})
        check(35)
        compare(commands.length, 2)
    }

    function test_repeat_at_limit_without_reading_data() { return rows() }
    function test_repeat_at_limit_without_reading(data) {
        start(data)
        snapshot(11, undefined, null, "demo-0", {[setting]: 99})
        verify(bridge.isDefault(setting))
        check(initial, "widget default")
        compare(commands.length, 0)
        slider.value = 99
        keyPress(Qt.Key_Right)
        commands[1].reply({value: "13"})
        slider.step(1, true)
        keyRelease(Qt.Key_Right)
        compare(commands.map(c => Number(c.args[2])), [99, 100])
        check(100)
        slider.value = lowest + 1
        keyClick(Qt.Key_Left)
        keyClick(Qt.Key_Left)
        compare(commands.slice(2).map(c => Number(c.args[2])), [lowest + 1, lowest])
        check(lowest)
    }

    // An older service can keep a choice that the AirPods ignored.
    function test_tone_below_the_minimum_sends_nothing() {
        start({tag: "chime"})
        snapshot(11, undefined, {value: 5, state: "unconfirmed"})
        check(15)
        snapshot(12, 50)
        mouseClick(slider, 0, slider.height / 2)
        compare(commands.map(c => c.args[2]), ["15"])
    }

    function test_restart_data() { return rows() }
    function test_restart(data) {
        start(data)
        for (const revision of [1, undefined]) {
            keyClick(Qt.Key_Right)
            commands[commands.length - 1].reply({value: String(bridge.revision + 1)})
            keyClick(Qt.Key_Right)
            const last = commands[commands.length - 1]
            snapshot(revision, 40)
            last.reply({value: revision ? "12" : "3"})
            slider.step(1, true)
            check(40)
        }
        compare(commands.length, 4)
    }

    function test_legacy_data() { return rows() }
    function test_legacy(data) {
        start(data, true)
        slider.value = 60
        const sent = {[setting]: 60}
        snapshot(undefined, 50, null, "demo-0", sent)
        commands[0].reply({value: "ok"})
        check(60)
        tryVerify(() => slider.canReselect, 5500)
        check(60)
        keyClick(Qt.Key_Right)
        compare(commands[1].args[2], "61")
        reject(1)
        check(60)
        reselect()
        compare(commands[2].args[2], "60")
        commands[2].reply({value: "ok"})
        check(60)
        snapshot(undefined, 59)
        check(59)
        compare(commands.length, 3)
    }

    function test_first_reading_during_handle_click_data() { return rows() }
    function test_first_reading_during_handle_click(data) {
        start(data)
        snapshot(11, undefined)
        check(initial, "widget default")
        const x = Math.round(slider.handle.x + slider.handle.width / 2)
        const y = slider.height / 2
        mousePress(slider, x, y)
        snapshot(12, 15)
        mouseMove(slider, x - 1, y)
        compare(Math.round(slider.valueAt(slider.position)), initial)
        mouseRelease(slider, x - 1, y)
        compare(commands.length, 0)
        check(15)
    }

    function test_drag_data() { return rows() }
    function test_drag(data) {
        start(data)
        const x = slider.width * 0.8
        const y = slider.height / 2
        mousePress(slider, x, y)
        const position = slider.position
        verify(position > 0.7)
        keyClick(Qt.Key_Shift)
        snapshot(11, 15)
        compare(slider.position, position)
        compare(commands.length, 0)
        mouseRelease(slider, x, y)
        compare(commands[0].args[2], String(Math.round(slider.valueAt(position))))
        reject(0)
        compare(bridge.lastError, "Command failed")
        check(15)
        compare(commands.length, 1)
    }

    function test_drag_across_reconnect_data() { return rows() }
    function test_drag_across_reconnect(data) {
        start(data)
        const y = slider.height / 2
        mousePress(slider, slider.width * 0.8, y)
        keyClick(Qt.Key_Shift)
        publish({status: "offline", revision: 11})
        snapshot(12, 35)
        mouseRelease(slider, slider.width * 0.25, y)
        check(35)
        compare(commands.length, 0)
    }

    function test_canceled_tone_drag_shows_new_session_value_data() {
        return [{tag: "restart", revision: 1, pair: "demo-0"},
                {tag: "switch", revision: 11, pair: "demo-1"}]
    }
    function test_canceled_tone_drag_shows_new_session_value(data) {
        start({tag: "chime"})
        const y = slider.height / 2
        mousePress(slider, slider.width * 0.8, y)
        verify(slider.pressed && slider.modified)
        snapshot(data.revision, 35, null, data.pair)
        verify(slider.pressed && slider.canceled)
        compare(findChild(hardware, "chimePercent").text, "35%")
        mouseRelease(slider, slider.width * 0.25, y)
        check(35)
        compare(commands.length, 0)
    }

    function reselect(drag = true) {
        const x = slider.leftPadding + slider.handle.width / 2 +
            slider.position * (slider.availableWidth - slider.handle.width)
        const y = slider.height / 2
        mousePress(slider, x, y)
        if (drag) mouseMove(slider, slider.width * 0.9, y)
        mouseRelease(slider, x, y)
    }

    function test_retry_unconfirmed_value_data() { return rows() }
    function test_retry_unconfirmed_value(data) {
        start(data)
        reselect()
        snapshot(11, 40, {value: 50, state: "sent"})
        reselect()
        compare(commands.length, 0)
        snapshot(12, 40, {value: 60, state: "unconfirmed"})
        check(60)
        reselect(false)
        compare(commands.length, 0)
        reselect()
        compare(commands.length, 1)
        compare(commands[0].args, ["demo-0", "remember." + setting, "60"])
        reselect()
        compare(commands.length, 1)
    }

    function test_retry_without_reading_data() { return rows() }
    function test_retry_without_reading(data) {
        start(data)
        snapshot(11, undefined)
        slider.value = 60
        reselect()
        compare(commands.length, 1)
        commands[0].reply({value: "12"})
        reselect()
        compare(commands.length, 1)
    }

    function test_release_at_initial_value() {
        start({tag: "level"})
        const x = slider.width / 2
        const y = slider.height / 2
        const touch = touchEvent(slider)
        touch.press(0, slider, x, y).commit()
        touch.move(0, slider, slider.width * 0.8, y).commit()
        tryVerify(() => slider.position > 0.7)
        snapshot(11, 15)
        touch.release(0, slider, x, y).commit()
        tryVerify(() => !slider.pressed)
        compare(slider.value, 50)
        compare(slider.position, 0.5)
        compare(commands.length, 1)
        compare(commands[0].args[2], "50")
    }

    function test_reverse_before_snapshot_data() { return rows() }
    function test_reverse_before_snapshot(data) {
        start(data)
        const y = slider.height / 2
        mouseClick(slider, slider.width * 0.8, y)
        const first = slider.value
        verify(first > 70)
        commands[0].reply({value: "11"})
        const travel = slider.availableWidth - slider.handle.width
        const middle = (50 - slider.from) / (slider.to - slider.from)
        mouseClick(slider, slider.leftPadding + slider.handle.width / 2 + middle * travel, y)
        compare(commands[1].args[2], "50")
        commands[1].reply({value: "12"})
        snapshot(11, 50, {value: first, state: "sent"})
        check(50)
        snapshot(13, 50)
        check(50)
        compare(commands.length, 2)
    }

    function test_rejected_follow_up_data() { return rows() }
    function test_rejected_follow_up(data) {
        start(data)
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        reject(1)
        compare(slider.value, 51)
        if (level) commands[0].reply({value: "11"})
        else reject(0)
        keyClick(Qt.Key_Right)
        compare(commands[2].args[2], level ? "52" : "51")
    }
}
