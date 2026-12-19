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
        const settings = {cycle: 6, optimized: 1, swipe: 1, chime: 60, press: 0, hold: 0, calls: 0, swipeInterval: 1}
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

    function test_picker_skipped_send_data() {
        return [
            {tag: "press", reading: 1},
            {tag: "already-saved", key: "press", reading: 1, saved: true},
            {tag: "swipeInterval", reading: 2}
        ]
    }

    function test_picker_skipped_send(data) {
        const key = data.key ?? data.tag
        if (data.saved) report({}, {press: 0}, "demo-0", {press: 1})
        const field = findChild(page, key)
        field.forceActiveFocus()
        delay = true
        keyClick(Qt.Key_Down)
        delayedReply({isError: false, value: "2"})
        keyClick(Qt.Key_Down)
        delayedReply({isError: false, value: "3"})
        const settings = {[key]: data.reading}
        report({}, settings, "demo-0", settings, {}, 2)
        compare(field.currentIndex, 2)
        // Wait skips the second Pending edit and delivers the repeated Reading.
        report({}, settings, "demo-0", {[key]: data.reading + 1}, {}, 4)
        compare(field.currentIndex, 1)
        keyClick(Qt.Key_Down)
        compare(commands[2], ["demo-0", "remember." + key, String(data.reading + 1)])
    }

    function test_repeated_call_choice_with_skipped_sends_data() {
        return [{tag: "all-readings", revisions: [2, 3]}, {tag: "skipped-first", revisions: [3]}]
    }

    function test_repeated_call_choice_with_skipped_sends(data) {
        const field = findChild(page, "calls")
        field.forceActiveFocus()
        delay = true
        for (const key of [Qt.Key_Down, Qt.Key_Up, Qt.Key_Down]) {
            keyClick(key)
            delayedReply({isError: false, value: String(commands.length + 1)})
        }
        compare(commands.map(args => args[2]), ["1", "0", "1"])
        for (const revision of data.revisions) {
            report({}, {calls: 0}, "demo-0", {calls: revision === 2 ? 1 : 0}, {}, revision)
            compare(field.currentIndex, 1)
        }
        report({}, {calls: 0}, "demo-0", {calls: 1}, {}, 4)
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
    }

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
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
        report({}, {}, "demo-0", {calls: 1}, {calls: {value: 1, state: "sent"}}, 2)
        compare(field.currentIndex, 1)
        report({}, {}, "demo-0", {calls: 1}, {}, 3)
        compare(field.currentIndex, 0)
        compare(hint.text, bridge.translate("Press twice to end the call."))
        compare(field.Accessible.name, bridge.translate("Single press on a call"))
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
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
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
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
        report({}, {}, "demo-0", {press: 1}, {press: {value: 1, state: "sent"}}, 2)
        compare(field.currentIndex, chosen)
        report({}, {press: 0}, "demo-0", {press: chosen}, {}, data.accepted ? 4 : 3)
        compare(field.currentIndex, 0)
        compare(field.Accessible.name, bridge.translate("Press speed"))
    }

    function test_picker_error_data() {
        return ["Service busy", "Invalid value", "No response", "Device changed", "Could not send command"]
            .map(message => ({tag: message}))
    }
    function test_picker_error(data) {
        delay = true
        const field = findChild(page, "press")
        report({}, {}, "demo-0", {press: 1}, {press: {value: 1, state: "sent"}})
        field.activated(2)
        compare(field.currentIndex, 2)
        report({}, {}, "demo-0", {press: 1}, {press: {value: 1, state: "unconfirmed"}})
        compare(field.currentIndex, 2)
        delayedReply({isError: true, error: {message: data.tag}})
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
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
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
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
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

    function test_picker_opened_after_legacy_write() {
        bridge.state = {status: "ready", current: "demo-0", device: {
            model: {controls: ["press"]}, settings: {press: 1}, sent: {press: 2}}}
        const popup = createTemporaryObject(lazyPage, test, {api: bridge})
        const field = findChild(popup, "press")
        compare(field.currentIndex, 2)
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
        tryVerify(() => field.Accessible.name.endsWith(bridge.translate("unconfirmed")), 5500)
        compare(field.currentIndex, 2)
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
        delayedReply({isError: false, value: "2"})
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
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
        verify(field.Accessible.name.endsWith(bridge.translate("sent")))
        report({}, missing, "demo-1", {hold: 2}, {hold: {value: 2, state: "unconfirmed"}}, 6)
        compare(field.currentIndex, 2)
        verify(field.Accessible.name.endsWith(bridge.translate("unconfirmed")))
        compare(commands.length, 2)
    }

    function test_restored_controls_wait_for_reports() {
        const sent = {cycle: 14, optimized: 0, chime: 0}
        function labels() {
            return [findChild(page, "cycleTitle").text, findChild(page, "toneTitle").text,
                    findChild(page, "optimized").text]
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
        report(sent, {}, "demo-1")
        verify(marked("sent"))
        bridge.state = {status: "offline", current: "demo-1"}
        report()
        verify(labels().every(label => !label.includes(" · ")))
        compare(commands, [])
    }
}
