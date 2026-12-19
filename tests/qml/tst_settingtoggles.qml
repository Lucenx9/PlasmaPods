import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "SettingsToggles"
    when: windowShown
    visible: true
    width: 402
    height: 900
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

    function report(changes = {}) {
        const settings = {mode: 2, one: 0, allowOff: 0, personal: 1, swipe: 1, optimized: 0}
        const model = {number: "A3063", controls: [...Object.keys(settings), "stem", "conversation"]}
        const device = {model, settings, levels: [], charging: [], stem: false}
        const state = {status: "ready", current: "demo-0", savedControls: {}, history_enabled: false,
                       pause: true, resume: true, duckMode: 2, proximity: false, exportBattery: false}
        bridge.state = Object.assign(state, changes, {device: Object.assign(device, changes.device)})
    }

    function open(section, key) {
        panel.preferences = true
        findChild(panel, "open" + section).clicked()
        const button = findChild(panel, key)
        tryVerify(() => button.visible && button.enabled && button.width > 0)
        waitForRendering(button, 150)
        return button
    }

    function init() {
        commands = []
        replies = []
        report()
    }
    function cleanup() {
        panel.preferences = false
        bridge.state = {}
    }

    function test_reverse_data() {
        return [
            {tag: "history", section: "History"},
            {tag: "proximity", section: "Nearby"},
            {tag: "autoConnect", section: "Nearby", nearby: true},
            {tag: "lidPopup", section: "Nearby", nearby: true},
            {tag: "exportBattery", section: "Desktop"},
            {tag: "indicator", section: "Desktop"},
            {tag: "resume", section: "Audio", on: true},
            {tag: "pauseLast", section: "Audio"},
            {tag: "duckResume", section: "Audio"},
            {tag: "restore", section: "Audio"},
            {tag: "stem", section: "Audio", saved: true},
            {tag: "personal", section: "Audio", saved: true, on: true, hardware: true},
            {tag: "one", section: "Audio", saved: true, hardware: true},
            {tag: "allowOff", section: "Audio", saved: true},
            {tag: "swipe", section: "Hardware", saved: true, on: true, hardware: true},
            {tag: "optimized", section: "Hardware", saved: true}
        ]
    }

    function test_reverse(data) {
        if (data.nearby) report({proximity: true})
        const button = open(data.section, data.tag)
        const key = (data.saved ? "remember." : "") + data.tag
        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        compare(commands[0], ["demo-0", key, data.on ? "0" : "1"])
        replies[0]({isError: false, value: "2"})
        keyClick(Qt.Key_Space)
        compare(commands[1], ["demo-0", key, data.on ? "1" : "0"])
        compare(button.enabledValue, !!data.on)
        if (data.hardware) {
            replies[1]({isError: false, value: "3"})
            report({revision: 2, device: {pendingEdits: {[data.tag]: {value: data.on ? 0 : 1, state: "sent"}}}})
            compare(button.enabledValue, !!data.on)
            report({revision: 3})
            compare(button.enabledValue, !!data.on)
        }
    }

    function test_history_intermediate_report() {
        const button = open("History", "history")
        mouseClick(button)
        mouseClick(button)
        compare(commands.length, 2)
        report({history_enabled: true})
        verify(!button.enabledValue)
        replies[1]({isError: true, error: {message: "Command failed"}})
        verify(button.enabledValue)
        mouseClick(button)
        compare(commands[2], ["demo-0", "history", "0"])
    }

    function test_crown_until_reply() {
        const model = {number: "A2096", controls: ["crown"]}
        report({revision: 1, device: {model, settings: {crown: 0}, pendingEdits: {}}})
        const button = open("Hardware", "crown")
        mouseClick(button)
        verify(button.enabledValue)
        replies[0]({isError: true, error: {message: "Service busy"}})
        verify(!button.enabledValue)
        mouseClick(button)
        replies[1]({isError: false, value: "2"})
        verify(button.enabledValue && button.text.endsWith(bridge.translate("sent")))
        const pendingEdits = {crown: {value: 1, state: "unconfirmed"}}
        report({revision: 3, device: {model, settings: {}, pendingEdits}})
        verify(button.enabledValue && button.text.endsWith(bridge.translate("unconfirmed")))
        report({revision: 4, device: {model, settings: {crown: 0}, pendingEdits: {}}})
        verify(!button.enabledValue)
        compare(commands.length, 2)
    }

    function test_fresh_permission_after_reversal_data() {
        return [
            {tag: "ordered", clicks: 2},
            {tag: "late-reply", clicks: 2, late: true},
            {tag: "coalesced", clicks: 3},
            {tag: "coalesced-late", clicks: 3, late: true},
            {tag: "skipped-middle", clicks: 3, firstSent: true},
            {tag: "skipped-middle-late", clicks: 3, firstSent: true, late: true}
        ]
    }

    function test_fresh_permission_after_reversal(data) {
        const button = open("Audio", "allowOff")
        for (let i = 0; i < data.clicks; ++i) {
            mouseClick(button)
            compare(commands[i], ["demo-0", "remember.allowOff", i % 2 ? "0" : "1"])
            if (data.firstSent && i === 0)
                report({savedControls: {allowOff: 1}, device: {settings: {allowOff: 0}, sent: {allowOff: 1}}})
            if (!data.late || i < data.clicks - 1) replies[i]({isError: false})
        }
        const requested = data.clicks % 2
        const savedControls = {allowOff: requested}
        const settings = {allowOff: 1 - requested, mode: 3}
        if (data.firstSent)
            report({savedControls, modes: [3, 2], device: {settings: {allowOff: 1}, sent: {allowOff: 1}}})
        report({savedControls, modes: [3, 2], device: {settings, sent: {allowOff: requested}}})
        compare(button.enabledValue, !!requested)

        // The next report disagrees with the latest click and the service clears sent.
        const modes = settings.allowOff ? [3, 2, 1] : [3, 2]
        report({savedControls, modes, device: {settings}})
        if (data.late) replies[data.clicks - 1]({isError: false})
        compare(button.enabledValue, !!settings.allowOff)
        verify(!button.awaitingReport)
        mouseClick(button)
        compare(commands[data.clicks], ["demo-0", "remember.allowOff", String(requested)])
    }

    function test_first_permission_send_is_also_the_last_choice() {
        const button = open("Audio", "allowOff")
        mouseClick(button)
        mouseClick(button)
        mouseClick(button)
        compare(commands.map(args => args[2]), ["1", "0", "1"])
        report({device: {settings: {allowOff: 0}, sent: {allowOff: 1}}})
        replies[0]({isError: false})
        report({device: {settings: {allowOff: 1}}})
        report({device: {settings: {allowOff: 1}, sent: {allowOff: 0}}})
        replies[1]({isError: false})
        verify(button.enabledValue, "The third click still wants On")
        replies[2]({isError: false})
        report({device: {settings: {allowOff: 0}, sent: {allowOff: 1}}})
        report({device: {settings: {allowOff: 1}}})
        verify(button.enabledValue && !button.awaitingReport)
    }

    function test_reverse_without_pending_edits() {
        const one = open("Audio", "one")
        mouseClick(one)
        replies[0]({isError: false, value: "ok"})
        function snapshot(value) {
            report({savedControls: {one: value}, device: {settings: {one: 0}, sent: {one: value}}})
        }
        snapshot(1)
        verify(one.enabledValue && one.text.endsWith(bridge.translate("sent")))
        tryVerify(() => one.text.endsWith(bridge.translate("unconfirmed")), 5500)
        snapshot(1)
        verify(one.enabledValue && one.text.endsWith(bridge.translate("unconfirmed")))
        mouseClick(one)
        compare(commands, [["demo-0", "remember.one", "1"], ["demo-0", "remember.one", "0"]])
        snapshot(0)
        replies[1]({isError: false, value: "ok"})
        verify(!one.enabledValue && one.text.endsWith(bridge.translate("sent")))
        report()
        compare(one.text, bridge.translate("Noise Cancellation with One AirPod"))
        compare(commands.length, 2)
    }

    function test_unconfirmed_audio_choices() {
        const savedControls = {allowOff: 0, one: 0}
        const model = {number: "A3047", controls: ["allowOff", "one"]}
        const settings = {one: 0}
        report({savedControls, device: {model, settings, sent: {allowOff: 0}}})
        const off = open("Audio", "allowOff")
        const one = findChild(panel, "one")
        const device = {model, settings, sent: {allowOff: 0}}
        function publish(value, state) {
            report({savedControls, device: Object.assign({}, device, {pendingEdits: {one: {value, state}}})})
        }
        mouseClick(one)
        publish(1, "sent")
        replies[0]({isError: false})
        mouseClick(one)
        publish(0, "sent")
        replies[1]({isError: false})
        const buttons = [off, one]
        verify(buttons.every(button => button.text.endsWith(bridge.translate("sent"))))
        publish(0, "unconfirmed")
        tryVerify(() => off.text.endsWith(bridge.translate("unconfirmed")), 5500)
        report(Object.assign({}, bridge.state, {volume: 70}))
        verify(buttons.every(button => button.text.endsWith(bridge.translate("unconfirmed"))))
        verify(buttons.every(button => !button.enabledValue))
        compare(commands, [["demo-0", "remember.one", "1"], ["demo-0", "remember.one", "0"]])

        // The fresh report for one matches its old reading. The report for allowOff disagrees.
        report({savedControls, device: {model, settings: {one: 0, allowOff: 1}}})
        compare(one.text, bridge.translate("Noise Cancellation with One AirPod"))
        compare(off.text, bridge.translate("Allow Off Mode"))
        verify(!one.enabledValue && off.enabledValue)
        compare(commands.length, 2)
    }

    function test_partial_pinned_reconnect() {
        const model = {number: "A3048", controls: ["mode", "personal", "level", "conversation"]}
        const settings = {mode: 3, personal: 1, level: 0, conversation: 0}
        report({restore: true, device: {model, settings}})
        bridge.state = {status: "offline", current: "demo-0"}
        const sent = {level: 0, conversation: 0}
        const pendingEdits = {personal: {value: 1, state: "sent"}}
        report({restore: true, device: {model, settings: {mode: 3}, sent, pendingEdits}})
        const personal = open("Audio", "personal")
        verify(findChild(panel, "restore").enabledValue)
        verify(personal.enabledValue && personal.text.endsWith(bridge.translate("sent")))
        compare(bridge.settings.level, 0)
        compare(bridge.conversation.value, 0)
        verify(bridge.conversation.awaitingReport)
        verify(!bridge.isDefault("level"))
        report({current: "demo-1", device: {model, settings: {mode: 3}}})
        verify(!findChild(panel, "restore").enabledValue)
        verify(!personal.enabledValue && bridge.isDefault("personal"))
        compare(bridge.settings.level, 50)
        verify(!bridge.conversation.awaitingReport)
        report({restore: true, device: {model, settings: {mode: 3, personal: 0, level: 40, conversation: 1}}})
        compare(personal.text, bridge.translate("Personalized Volume"))
        verify(!personal.enabledValue)
        compare(bridge.settings.level, 40)
        compare(bridge.conversation.value, 1)
        compare(commands, [])
    }

    function test_restored_choice_deadline() {
        const device = {settings: {}, sent: {allowOff: 0}}
        report({device})
        const off = open("Audio", "allowOff")
        verify(off.text.endsWith(bridge.translate("sent")), off.text)
        tryVerify(() => off.text.endsWith(bridge.translate("unconfirmed")), 5500)
        report({current: "demo-1", device})
        verify(off.text.endsWith(bridge.translate("sent")))
        bridge.state = {status: "offline", current: "demo-1"}
        report({current: "demo-1", savedControls: {allowOff: 0}, device: {settings: {}}})
        verify(!off.enabledValue && off.text.endsWith(bridge.translate("saved")))
        compare(commands.length, 0)
    }

    function test_missing_report() {
        report({device: {settings: {}}})
        const button = open("Audio", "one")
        verify(button.text.endsWith(bridge.translate("widget default")))
        compare(button.Accessible.description, bridge.translate("To use it, select ANC under Noise Control."))
        mouseClick(button)
        const options = findChild(button, "toggleOptions")
        tryCompare(options, "opened", true)
        compare(commands.length, 0)
        verify(waitForPolish(options.contentItem))
        mouseClick(options.itemAt(0))
        tryCompare(options, "visible", false)
        compare(commands, [["demo-0", "remember.one", "1"]])
        report({device: {settings: {}, pendingEdits: {one: {value: 1, state: "sent"}}}})
        replies[0]({isError: false})
        verify(button.enabledValue && button.text.endsWith(bridge.translate("sent")))
        report({device: {settings: {one: 1}}})
        verify(button.enabledValue && !button.text.endsWith(bridge.translate("sent")))
        compare(commands.length, 1)
    }

    function test_language_change() {
        report({language: 1})
        mouseClick(open("Audio", "personal"))
        const device = {pendingEdits: {personal: {value: 0, state: "sent"}}}
        report({language: 1, device})
        replies[0]({isError: false})
        report({language: 2, device})
        const button = findChild(panel, "personal")
        tryVerify(() => button.visible && button.width > 0)
        waitForRendering(button, 150)
        verify(button.text.endsWith(bridge.translate("sent")))
        mouseClick(button)
        compare(commands[1], ["demo-0", "remember.personal", "1"])
    }

    function test_pending_pause_off_data() {
        return [
            {tag: "auto", key: "resume"},
            {tag: "auto-rejected", key: "resume", reject: true},
            {tag: "last", key: "pauseLast"},
            {tag: "last-rejected", key: "pauseLast", reject: true},
            {tag: "speech", key: "duckResume"},
            {tag: "speech-rejected", key: "duckResume", reject: true}
        ]
    }

    function test_pending_pause_off(data) {
        const autoPause = data.key !== "duckResume"
        if (autoPause) {
            verify(waitForPolish(panel))
            mouseClick(findChild(panel, "pause"))
        }
        const mode = open("Audio", "duckMode")
        if (!autoPause) {
            mode.forceActiveFocus()
            keyClick(Qt.Key_Up)
        }
        const option = findChild(panel, data.key)
        mouseClick(option)
        compare(commands, [["demo-0", autoPause ? "pause" : "duckMode", autoPause ? "0" : "1"]])
        replies[0]({isError: !!data.reject, error: {message: "Could not save settings"}})
        report({volume: 60})
        mouseClick(option)
        if (data.reject) compare(commands[1], ["demo-0", data.key, data.key === "resume" ? "0" : "1"])
        else compare(commands.length, 1)
    }

    function test_pending_pause_pair_change_data() { return test_reset_data() }

    function test_pending_pause_pair_change(data) {
        verify(waitForPolish(panel))
        mouseClick(findChild(panel, "pause"))
        if (data.tag === "reconnect") bridge.state = {status: "offline", current: data.pair}
        report({current: data.pair, resume: false, pauseLast: true, device: {settings: {}}})
        const last = open("Audio", "pauseLast")
        const resume = findChild(panel, "resume")
        replies[0]({isError: false})
        verify(last.enabled && last.enabledValue)
        verify(resume.enabled && !resume.enabledValue)
        mouseClick(last)
        compare(commands, [["demo-0", "pause", "0"], [data.pair, "pauseLast", "0"]])
    }

    function test_pending_auto_pause_reversal() {
        const pause = findChild(panel, "pause")
        verify(waitForPolish(panel))
        mouseClick(pause)
        mouseClick(pause)
        replies[0]({isError: false})
        open("Audio", "duckMode")
        const resume = findChild(panel, "resume")
        mouseClick(resume)
        compare(commands.length, 2)
        replies[1]({isError: false})
        mouseClick(resume)
        compare(commands[2], ["demo-0", "resume", "0"])
    }

    function test_rejected_return_to_pause_data() {
        return [{tag: "in-order"}, {tag: "late-reply", late: true}, {tag: "both-rejected", rejectBoth: true}]
    }

    function test_rejected_return_to_pause(data) {
        const mode = open("Audio", "duckMode")
        const resume = findChild(panel, "duckResume")
        mode.forceActiveFocus()
        keyClick(Qt.Key_Up)
        keyClick(Qt.Key_Down)
        const rejected = {isError: true, error: {message: "Could not save settings"}}
        if (!data.late) replies[0](data.rejectBoth ? rejected : {isError: false})
        replies[1](rejected)
        mouseClick(resume)
        if (data.rejectBoth) {
            compare(commands[2], ["demo-0", "duckResume", "1"])
            return
        }
        compare(commands.length, 2)
        if (data.late) replies[0]({isError: false})
        report({volume: 60})
        compare(mode.currentIndex, 1)
        verify(!resume.enabled)
    }

    function test_reverse_speech_pause_data() {
        return [{tag: "intermediate", intermediate: true}, {tag: "coalesced", coalesced: true}, {tag: "rejected", reject: true},
                {tag: "late-reply", late: true}, {tag: "late-report", lateReport: true}, {tag: "confirmed-on", on: true}]
    }

    function test_reverse_speech_pause(data) {
        const resume = open("Audio", "duckResume")
        const mode = findChild(panel, "duckMode")
        mouseClick(resume)
        replies[0]({isError: false})
        if (data.on) report({duckResume: true})
        mode.forceActiveFocus()
        keyClick(Qt.Key_Up)
        if (data.reject) {
            replies[1]({isError: true, error: {message: "Could not save settings"}})
            verify(resume.enabled && resume.enabledValue)
            return
        }
        if (!data.late) replies[1]({isError: false})
        if (data.intermediate) report({duckMode: 1})
        keyClick(Qt.Key_Down)
        compare(commands[2], ["demo-0", "duckMode", "2"])
        replies[2]({isError: false})
        // Wait can skip the reset or deliver it after the next edit.
        if (data.intermediate || data.coalesced) report()
        verify(waitForPolish(panel))
        mouseClick(resume)
        compare(commands[3], ["demo-0", "duckResume", "1"])
        replies[3]({isError: false})
        if (data.late) replies[1]({isError: false})
        if (data.lateReport) report({duckResume: true})
        if (!data.intermediate && !data.coalesced) {
            report({duckMode: 1})
            report()
        }
        verify(resume.enabledValue)
        report({duckResume: true})
        verify(resume.enabledValue)
    }

    function test_pending_proximity_off_data() {
        return [{tag: "autoConnect"}, {tag: "lidPopup"}]
    }

    function test_pending_proximity_off(data) {
        report({proximity: true, autoConnect: false, lidPopup: false})
        const proximity = open("Nearby", "proximity")
        const option = findChild(panel, data.tag)
        mouseClick(option)
        replies[0]({isError: false})
        mouseClick(proximity)
        mouseClick(option)
        compare(commands, [["demo-0", data.tag, "1"], ["demo-0", "proximity", "0"]])

        replies[1]({isError: true, error: {message: "Could not save settings"}})
        verify(option.enabled && option.enabledValue)
        mouseClick(option)
        compare(commands[2], ["demo-0", data.tag, "0"])
    }

    function test_reverse_proximity_data() {
        return [{tag: "in-order", first: 1, last: 2}, {tag: "late-off", first: 2, last: 1}]
    }

    function test_reverse_proximity(data) {
        report({proximity: true, autoConnect: false})
        const option = open("Nearby", "autoConnect")
        const proximity = findChild(panel, "proximity")
        mouseClick(option)
        replies[0]({isError: false})
        mouseClick(proximity)
        mouseClick(proximity)
        compare(commands[2], ["demo-0", "proximity", "1"])
        replies[data.first]({isError: false})
        verify(!option.enabled)
        replies[data.last]({isError: false})
        // Wait can skip both the autoConnect update and the proximity off state.
        report({proximity: true, autoConnect: false})
        verify(option.enabled && !option.enabledValue)
        mouseClick(option)
        compare(commands[3], ["demo-0", "autoConnect", "1"])
    }

    function test_proximity_resets_confirmed_options_data() {
        return [{tag: "autoConnect"}, {tag: "lidPopup", late: true}]
    }

    function test_proximity_resets_confirmed_options(data) {
        report({proximity: true, autoConnect: true, lidPopup: true})
        const option = open("Nearby", data.tag)
        const proximity = findChild(panel, "proximity")
        mouseClick(proximity)
        mouseClick(proximity)
        replies[data.late ? 1 : 0]({isError: false})
        verify(!option.enabled)
        replies[data.late ? 0 : 1]({isError: false})
        verify(option.enabled && !option.enabledValue)
        mouseClick(option)
        compare(commands[2], ["demo-0", data.tag, "1"])
        replies[2]({isError: false})
        // Wait can still deliver the reset after the new opt-in.
        report({proximity: false})
        verify(!option.enabled)
        report({proximity: true})
        verify(option.enabled && option.enabledValue)
        report({proximity: true, [data.tag]: true})
        mouseClick(option)
        compare(commands[3], ["demo-0", data.tag, "0"])
    }

    function test_disable_proximity() {
        report({proximity: true, autoConnect: false})
        const button = open("Nearby", "autoConnect")
        mouseClick(button)
        replies[0]({isError: false})
        mouseClick(findChild(panel, "proximity"))
        compare(commands[1], ["demo-0", "proximity", "0"])
        replies[1]({isError: false})
        verify(!button.enabled)
        // The intermediate autoConnect update can be skipped entirely.
        report({proximity: false, autoConnect: false})
        verify(!button.enabled && !button.enabledValue)
        report({proximity: true, autoConnect: false})
        verify(button.enabled && !button.enabledValue)
    }

    function test_reset_data() {
        return [{tag: "switch", pair: "demo-1"}, {tag: "reconnect", pair: "demo-0"}]
    }

    function test_reset(data) {
        const button = open("Nearby", "proximity")
        mouseClick(button)
        compare(commands[0], ["demo-0", "proximity", "1"])
        verify(!findChild(panel, "autoConnect").enabled)
        if (data.tag === "reconnect") bridge.state = {status: "offline", current: data.pair}
        report({current: data.pair})
        mouseClick(open("Nearby", "proximity"))
        replies[0]({isError: true, error: {message: "Device changed"}})
        compare(commands[1], [data.pair, "proximity", "1"])
        verify(button.enabledValue)
    }
}
