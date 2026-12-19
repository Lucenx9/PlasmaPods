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

    function report(sent = {}, changes = {}, current = "demo-0", savedControls = sent) {
        const settings = {cycle: 6, optimized: 1, swipe: 1, chime: 60, press: 0, hold: 0, calls: 0, swipeInterval: 1}
        const model = {number: "A3063", controls: Object.keys(settings)}
        bridge.state = {status: "ready", current, cycle_mask: 14, savedControls,
                        device: {model, sent, settings: Object.assign(settings, changes)}}
    }
    function init() {
        delay = false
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
        bridge.state = {status: "offline", current: "demo-0"}
        const saved = {optimized: 0}
        report({}, {optimized: undefined}, "demo-0", saved)
        verify(!button.visible)
        report({}, {optimized: 1}, "demo-0", saved)
        verify(button.visible && button.enabledValue)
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

    function test_cycle_report_before_reply_data() {
        return [{tag: "same", value: 6}, {tag: "skipped-hint", value: 10, skip: true}]
    }
    function test_cycle_report_before_reply(data) {
        delay = true
        const adaptive = findChild(page, "cycle8")
        mouseClick(adaptive)
        mouseClick(findChild(page, "applyCycle"))
        if (!data.skip) report({cycle: 14})
        report({}, {cycle: data.value}, "demo-0", {cycle: 14})
        delayedReply({isError: false})
        for (const bit of [2, 4, 8])
            compare(findChild(page, "cycle" + bit).checked, !!(data.value & bit))
        compare(findChild(page, "cycleTitle").text, bridge.translate("Listening mode cycle"))
    }

    function test_cycle_report_during_second_apply() {
        const apply = findChild(page, "applyCycle")
        mouseClick(findChild(page, "cycle8"))
        mouseClick(apply)
        report({cycle: 14})
        mouseClick(findChild(page, "cycle2"))
        delay = true
        mouseClick(apply)
        report()
        delayedReply({isError: true, error: {message: "Command failed"}})
        verify(apply.enabled, "Keep the second draft for retry")
        mouseClick(apply)
        compare(commands[2], ["demo-0", "remember.cycle", "12"])
    }

    function test_tone_report_before_reply_data() {
        return [{tag: "same", value: 60}, {tag: "skipped-hint", value: 55, skip: true}]
    }
    function test_tone_report_before_reply(data) {
        delay = true
        const tone = findChild(page, "chime")
        tone.value = 50
        if (!data.skip) report({chime: 50})
        report({}, {chime: data.value}, "demo-0", {chime: 50})
        delayedReply({isError: false})
        compare(tone.value, data.value)
        compare(tone.Accessible.name, bridge.translate("Tone volume"))
    }

    function test_tone_reversal_data() {
        return [
            {tag: "accepted", sends: [61], next: "62"}, {tag: "late-reply", late: true, next: "62"},
            {tag: "skipped-hint", secondSaved: 62, next: "62"},
            {tag: "external", secondSaved: 61, next: "63"},
            {tag: "saved-between-reports", firstSaved: 62, secondSaved: 61, next: "62"},
            {tag: "saved-only", savedOnly: true, secondSaved: 61, next: "62"},
            {tag: "final-send", sends: [62, 61], next: "63"},
            {tag: "different-report", repeated: true, secondSaved: 61, next: "63"},
            {tag: "rejected", reject: true, next: "63"}
        ]
    }

    function test_tone_reversal(data) {
        const tone = findChild(page, "chime")
        tone.forceActiveFocus()
        keyClick(Qt.Key_Right)
        keyClick(Qt.Key_Right)
        delay = !!(data.late || data.reject)
        keyClick(Qt.Key_Left)
        for (const chime of data.sends ?? []) report({chime})
        report({}, {chime: 61}, "demo-0", {chime: data.firstSaved ?? 61})
        if (data.reject) {
            delayedReply({isError: true, error: {message: "Command failed"}})
        } else if (data.secondSaved !== undefined) {
            if (data.firstSaved === undefined) compare(tone.Accessible.name, bridge.translate("Tone volume"))
            if (data.savedOnly) report({}, {chime: 61}, "demo-0", {chime: 62})
            if (data.repeated) report({chime: 61}, {chime: 61})
            report({}, {chime: 62}, "demo-0", {chime: data.secondSaved})
        } else {
            report({chime: 62}, {chime: 61})
            if (data.late) delayedReply({isError: false})
        }
        keyClick(Qt.Key_Right)
        compare(commands.map(args => args[2]), ["61", "62", "61", data.next])
    }

    function test_press_speed_after_two_choices() {
        const field = findChild(page, "press")
        field.activated(1)
        report({press: 1})
        field.activated(2)
        report({press: 2})
        report()
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Press speed"))
    }

    function test_picker_skipped_send_data() {
        return [
            {tag: "press", reading: 1},
            {tag: "already-saved", key: "press", reading: 1, saved: true},
            {tag: "swipeInterval", reading: 2, late: true}
        ]
    }

    function test_picker_skipped_send(data) {
        const key = data.key ?? data.tag
        if (data.saved) report({}, {press: 0}, "demo-0", {press: 1})
        const field = findChild(page, key)
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        delay = !!data.late
        keyClick(Qt.Key_Down)
        const settings = {[key]: data.reading}
        report({}, settings, "demo-0", settings)
        compare(field.currentIndex, 2)

        // Wait skips the sent hint. The saved choice changes but the device repeats its reading.
        report({}, settings, "demo-0", {[key]: data.reading + 1})
        if (data.late) delayedReply({isError: false})
        compare(field.currentIndex, 1)
        compare(commands.length, 2)
        keyClick(Qt.Key_Down)
        compare(commands[2], ["demo-0", "remember." + key, String(data.reading + 1)])
    }

    function test_unchanged_hold_before_reply() {
        const field = findChild(page, "hold")
        delay = true
        field.activated(1)
        report({}, {hold: 0}, "demo-0", {hold: 1})
        delayedReply({isError: false})
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Press and Hold"))
    }

    function test_rejected_follow_up_keeps_press_reading() {
        const field = findChild(page, "press")
        field.activated(1)
        delay = true
        field.activated(2)
        report({}, {press: 0}, "demo-0", {press: 1})
        compare(field.currentIndex, 2)
        delayedReply({isError: true, error: {message: "Command failed"}})
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Press speed"))
    }

    function test_press_reversal_after_skipped_first_report_data() {
        return [
            {tag: "saved-middle", reading: 0, saved: 2},
            {tag: "reported-middle", reading: 2, saved: 1}
        ]
    }

    function test_press_reversal_after_skipped_first_report(data) {
        const field = findChild(page, "press")
        field.activated(1)
        field.activated(2)
        field.activated(1)
        if (data.saved === 2) report({press: 2})
        report({}, {press: data.reading}, "demo-0", {press: data.saved})
        compare(field.currentIndex, 1)
        report({}, {press: 0}, "demo-0", {press: 1})
        compare(field.currentIndex, 0)
    }

    function test_first_call_report_after_both_sends() {
        const field = findChild(page, "calls")
        field.activated(1)
        field.activated(0)
        report({calls: 1})
        report({calls: 0})
        report({}, {calls: 1}, "demo-0", {calls: 0})
        compare(field.currentIndex, 0, "The first report may still belong to the first choice")
        report({}, {calls: 0}, "demo-0", {calls: 0})
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
    }

    function test_repeated_call_choice_with_skipped_sends_data() {
        return [{tag: "all-readings", saved: [1, 0]}, {tag: "skipped-first", saved: [0]}]
    }

    function test_repeated_call_choice_with_skipped_sends(data) {
        const field = findChild(page, "calls")
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Up)
        keyClick(Qt.Key_Down)
        compare(commands.map(args => args[2]), ["1", "0", "1"])
        for (const calls of data.saved) {
            report({}, {calls: 0}, "demo-0", {calls})
            compare(field.currentIndex, 1, "An earlier reply must not undo the last edit")
        }
        report({}, {calls: 0}, "demo-0", {calls: 1})
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
    }

    function test_report_confirms_the_shown_default() {
        const withoutPress = sent => {
            report(sent)
            const state = bridge.state
            delete state.device.settings.press
            bridge.state = Object.assign({}, state)
        }
        withoutPress({})
        const field = findChild(page, "press")
        compare(field.currentIndex, 0)
        field.activated(0)
        compare(commands, [["demo-0", "remember.press", "0"]])
        withoutPress({press: 0})
        report({}, {press: 0}, "demo-0", {press: 0})
        compare(field.Accessible.name, bridge.translate("Press speed"))
    }

    function test_restored_press_report_before_reply() {
        report({press: 1})
        delay = true
        const field = findChild(page, "press")
        field.activated(2)
        report({press: 2})
        report({}, {press: 1}, "demo-0", {press: 2})
        delayedReply({isError: false})
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Press speed"))
    }

    function test_repeated_call_report_after_reversal_data() {
        return [
            {tag: "accepted"}, {tag: "late-reply", late: true}, {tag: "skipped-send", skip: true},
            {tag: "two-reversals", twoReversals: true, late: true},
            {tag: "report-between-reversals", twoReversals: true, between: true, late: true},
            {tag: "delayed-intermediate-send", twoReversals: true, intermediate: true, late: true}
        ]
    }

    function test_repeated_call_report_after_reversal(data) {
        const field = findChild(page, "calls")
        field.forceActiveFocus()
        if (data.twoReversals) {
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Up)
            if (data.between) report({}, {calls: 1}, "demo-0", {calls: 1})
        }
        keyClick(Qt.Key_Down)
        delay = !!data.late
        keyClick(Qt.Key_Up)
        if (!data.between) report({}, {calls: 1}, "demo-0", {calls: 1})
        if (data.between || data.intermediate) {
            report({calls: 1}, {calls: 1})
            report({}, {calls: 1}, "demo-0", {calls: 1})
        }
        compare(field.currentIndex, 0, "The first report must not undo the reversal")
        if (!data.skip) report({calls: 0}, {calls: 1})
        report({}, {calls: 1}, "demo-0", {calls: 0})
        compare(field.currentIndex, 1)
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
        compare(findChild(page, "doublePressAction").text, bridge.translate("Press twice to mute or unmute."))
        if (data.late) delayedReply({isError: false})
        compare(field.currentIndex, 1)
        const reversal = [["demo-0", "remember.calls", "1"], ["demo-0", "remember.calls", "0"]]
        compare(commands, data.twoReversals ? reversal.concat(reversal) : reversal)
    }

    function test_call_report_before_reply() {
        delay = true
        const field = findChild(page, "calls")
        field.activated(1)
        report({calls: 1})
        report()
        delayedReply({isError: false})
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
    }

    function test_call_action_before_state_update() {
        const field = findChild(page, "calls")
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        compare(commands, [["demo-0", "remember.calls", "1"]])
        compare(field.currentIndex, 1)
        const hint = findChild(page, "doublePressAction")
        verify(hint.visible)
        compare(hint.text, bridge.translate("Press twice to mute or unmute."))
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
        compare(commands, [])
        const calls = findChild(page, "calls")
        calls.activated(calls.currentIndex)
        verify(calls.Accessible.name.endsWith(bridge.translate("sent")), calls.Accessible.name)
        report({}, {calls: 1}, "demo-0", {calls: 1})
        compare(calls.Accessible.name, bridge.translate("Single press on a call"))
        report(sent, {}, "demo-1")
        verify(marked("sent"))
        bridge.state = {status: "offline", current: "demo-1"}
        report()
        verify(labels().every(label => !label.includes(" · ")))
        compare(commands, [["demo-0", "remember.calls", "1"]])
    }
}
