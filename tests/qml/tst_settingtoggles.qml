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
    property alias commands: bridge.commands
    property alias replies: bridge.replies

    ToggleBridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function report(changes = {}) {
        const settings = {mode: 2, one: 0, allowOff: 0, personal: 1, swipe: 1, optimized: 0}
        const model = {number: "A3063", controls: [...Object.keys(settings), "stem", "conversation"]}
        const device = {model, settings, levels: [], charging: [], stem: false}
        const state = {status: "ready", current: "demo-0", savedControls: {}, history_enabled: false,
                       pause: true, resume: true, duckMode: 2, proximity: false, exportBattery: false}
        bridge.publish(test, Object.assign(state, changes, {device: Object.assign(device, changes.device)}))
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
        bridge.publish(test, {status: "offline"})
        bridge.state = {} // App preferences survive going offline, but must not leak into the next test.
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
            {tag: "allowOff", section: "Audio", saved: true, hardware: true},
            {tag: "swipe", section: "Hardware", saved: true, on: true, hardware: true},
            {tag: "optimized", section: "Hardware", saved: true, hardware: true}
        ]
    }

    function test_reverse(data) {
        if (data.nearby) report({proximity: true})
        if (data.hardware) report({revision: 1, device: {pendingEdits: {}}})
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
            report({revision: 3, device: {pendingEdits: {}}})
            compare(button.enabledValue, !!data.on)
        }
    }

    function test_hidden_osd_after_restart() {
        report({revision: 42})
        const osd = open("Desktop", "osd")
        osd.forceActiveFocus(Qt.TabFocusReason)
        verify(osd.activeFocus)
        report({revision: 1, device: {model: null, settings: {}}})
        verify(!osd.visible)
        keyClick(Qt.Key_Space)
        compare(commands, [])
        report({revision: 2})
        verify(osd.visible && osd.enabled)
        osd.Accessible.toggleAction()
        compare(commands, [["demo-0", "osd", "1"]])
    }

    function test_profile_errors_belong_to_the_slot_data() {
        return ["profileSave", "profileDelete", "profileRule", "profileDetect"].map(tag => ({tag}))
    }
    function test_profile_errors_belong_to_the_slot(data) {
        report({revision: 41})
        bridge.send(data.tag, data.tag === "profileRule" ? "1:music" : 1)
        bridge.send(data.tag, data.tag === "profileRule" ? "2:music" : 2)
        replies[1]({value: "42"})
        replies[0]({isError: true, error: {message: "Could not save settings"}})
        compare(bridge.lastError, "Could not save settings")
    }

    function test_late_setting_error_data() {
        return [{tag: "independent"}, {tag: "retry", retry: true}, {tag: "restart", restart: true}]
    }
    function test_late_setting_error(data) {
        report({revision: 41})
        const alerts = open("Desktop", "alerts")
        mouseClick(alerts)
        mouseClick(data.retry ? alerts : findChild(panel, "indicator"))
        compare(commands.length, 2)
        report({revision: data.restart ? 1 : 42, indicator: !data.retry})
        replies[1]({value: "42"})
        const failure = "Could not save settings"
        replies[0]({isError: true, error: {message: failure}})
        const error = findChild(panel, "commandError")
        compare(error.text, data.restart || data.retry ? "" : bridge.translate(failure))
        mouseClick(alerts)
        replies[2]({value: "43"})
        compare(error.text, "")
    }

    function test_global_preference_during_pair_switch_data() {
        return [
            {tag: "language", picker: true},
            {tag: "indicator"},
            {tag: "legacy language rejection", picker: true, reject: true},
            {tag: "indicator save failure", reject: true},
            {tag: "late failure after restart", restart: true}
        ]
    }

    function test_global_preference_during_pair_switch(data) {
        report({revision: 40, language: 1, indicator: false})
        panel.preferences = true
        const field = data.picker ? findChild(panel, "languagePicker") : open("Desktop", "indicator")
        const selected = () => data.picker ? field.currentIndex === 2 : field.checked
        if (data.picker) field.activated(2)
        else mouseClick(field)
        verify(selected())
        compare(commands[0], data.picker ? ["demo-0", "language", "2"] : ["demo-0", "indicator", "1"])

        const publish = (revision, changed = false) => report({
            revision, current: "demo-1", language: changed ? 2 : 1, indicator: changed
        })
        publish(data.restart ? 1 : 41)
        if (data.reject || data.restart) {
            const error = data.picker ? "Device changed" : "Could not save settings"
            replies[0]({isError: true, error: {message: error}})
            compare(bridge.lastError, data.restart ? "" : error)
            verify(!selected())
            return
        }
        verify(selected())
        replies[0]({value: "43"})
        publish(42)
        verify(selected())
        publish(43, true)
        publish(44)
        verify(!selected())
    }

    function test_reconnect_discards_all_pair_errors() {
        report({revision: 40, sessionRevision: 1})
        bridge.send("pause", 0)
        bridge.send("popup", 0)
        bridge.send("indicator", 1)
        report({revision: 41, sessionRevision: 41})
        for (const reply of replies.slice(0, 2))
            reply({isError: true, error: {message: "Device changed"}})
        compare(bridge.lastError, "")
        replies[2]({isError: true, error: {message: "Could not save settings"}})
        compare(bridge.lastError, "Could not save settings")
    }

    function test_pair_error_does_not_hide_a_late_preference_failure() {
        report({revision: 40, language: 1})
        panel.preferences = true
        const field = findChild(panel, "languagePicker")
        field.activated(2)
        bridge.send("pause", 0)
        replies[1]({isError: true, error: {message: "Service busy"}})
        compare(bridge.lastError, "Service busy")
        report({revision: 41, current: "demo-1", language: 1})
        compare(bridge.lastError, "")
        replies[0]({isError: true, error: {message: "Could not save settings"}})
        compare(field.currentIndex, 1)
        compare(bridge.lastError, "Could not save settings")
        report({revision: 42, language: 1})
        compare(bridge.lastError, "Could not save settings")
        field.activated(2)
        replies[2]({value: "43"})
        report({revision: 43, language: 2})
        compare(bridge.lastError, "")
        compare(field.currentIndex, 2)
    }

    function test_language_choice_follows_the_service_offline() {
        report({revision: 40, language: 1})
        panel.preferences = true
        const ready = findChild(panel, "languagePicker")
        verify(ready.visible)
        ready.activated(2)
        compare(ready.currentIndex, 2)
        replies[0]({value: "43"})
        bridge.publish(test, {status: "offline", language: 1, revision: 41})
        const offline = findChild(findChild(panel, "offlineUpdates").parent, "languagePicker")
        verify(offline.visible)
        compare(offline.currentIndex, 2)
        offline.activated(0)
        replies[1]({isError: true, error: {message: "Could not save settings"}})
        compare(offline.currentIndex, 2)
        report({revision: 43, language: 2})
        panel.preferences = true
        compare(ready.currentIndex, 2)
        report({revision: 44, language: 1})
        compare(ready.currentIndex, 1)
    }

    function test_indicator_reply_while_page_is_hidden() {
        report({revision: 1, indicator: false})
        mouseClick(open("Desktop", "indicator"))
        findChild(panel, "preferences").clicked()
        replies[0]({value: "3"})
        report({revision: 2, indicator: false})
        const indicator = open("Desktop", "indicator")
        verify(indicator.enabledValue)
        report({revision: 3, indicator: true})
        report({revision: 4, indicator: false})
        verify(!indicator.enabledValue)
        compare(commands, [["demo-0", "indicator", "1"]])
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

    function test_unsaved_control_data() {
        return [
            {tag: "en", language: 1, warning: "Could not save settings"},
            {tag: "it", language: 2, warning: "Impossibile salvare le impostazioni"}
        ]
    }

    function test_unsaved_control(data) {
        const language = data.language
        report({revision: 1, language, device: {pendingEdits: {}}})
        const button = open("Audio", "personal")
        mouseClick(button)
        compare(commands, [["demo-0", "remember.personal", "0"]])
        const error = "Could not save settings"
        replies[0]({value: "2"})
        verify(!button.enabledValue, "Off stays visible before Wait catches up")
        const pendingEdits = {personal: {value: 0, state: "sent"}}
        report({revision: 2, language, error, device: {pendingEdits}})
        verify(!button.enabledValue)
        compare(button.text, button.title)
        const warning = findChild(panel, "commandError")
        verify(warning.visible)
        compare(warning.text, data.warning)
        compare(warning.Accessible.role, Accessible.AlertMessage)
        compare(warning.Accessible.name, data.warning)
        const device = {settings: {personal: 0}, pendingEdits: {}}
        report({revision: 3, language, error, device})
        verify(!button.enabledValue)
        compare(button.text, button.title)
        report({revision: 4, language, error, device, pause: false})
        verify(warning.visible)
        compare(warning.text, data.warning)
        bridge.send("clearHistory", 1)
        const failure = "Battery history unavailable"
        replies[1]({isError: true, error: {message: failure}})
        compare(warning.text, data.warning + "\n" + bridge.translate(failure))
        compare(warning.Accessible.name, warning.text)
        bridge.send("clearHistory", 1)
        replies[2]({isError: false, value: "4"})
        compare(warning.text, data.warning)
        report({revision: 5, language, error: "", device, pause: false, savedControls: {personal: 0}})
        verify(!warning.visible)
        compare(warning.text, "")
        verify(!button.enabledValue)
        compare(commands.length, 3)
    }

    function test_rejected_retry_after_mode_timeout() {
        report({revision: 2, error: "AirPods did not confirm the listening mode"})
        bridge.send("mode", 3)
        const failure = "Could not send command"
        replies[0]({isError: true, error: {message: failure}})
        compare(findChild(panel, "commandError").text, bridge.translate(failure))
    }

    function test_unsaved_control_reset_data() {
        return [{tag: "switch", current: "demo-1"}, {tag: "reconnect", current: "demo-0"}]
    }

    function test_unsaved_control_reset(data) {
        const error = "Could not save settings"
        const device = {settings: {personal: 0}, pendingEdits: {}}
        report({revision: 41, error, device})
        let button = open("Audio", "personal")
        const warning = findChild(panel, "commandError")
        verify(warning.visible)
        mouseClick(button)
        verify(button.enabledValue)
        compare(commands, [["demo-0", "remember.personal", "1"]])
        if (data.tag === "reconnect") {
            bridge.publish(test, {revision: 43, status: "offline", current: data.current, error: ""})
            verify(!warning.visible)
        }
        report({revision: 44, current: data.current, device, error: ""})
        if (data.tag === "reconnect") button = open("Audio", "personal")
        verify(!button.enabledValue && !warning.visible)
        // The reply for the previous session arrives after the new Reading.
        replies[0]({value: "42"})
        verify(!button.enabledValue && !warning.visible)
        compare(commands.length, 1)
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
        verify(button.enabledValue)
        compare(button.text, button.title)
        const pendingEdits = {crown: {value: 1, state: "unconfirmed"}}
        report({revision: 3, device: {model, settings: {}, pendingEdits}})
        verify(button.enabledValue && button.text.endsWith(bridge.translate("unconfirmed")))
        report({revision: 4, device: {model, settings: {crown: 0}, pendingEdits: {}}})
        verify(!button.enabledValue)
        compare(commands.length, 2)
    }

    function test_charge_limit() {
        const settings = {optimized: 1, swipe: 1}
        report({revision: 1, device: {settings, pendingEdits: {}}})
        const button = open("Hardware", "optimized")
        verify(button.checked, "Qt reads the native checked property when accessibility starts")
        mouseClick(button)
        compare(commands, [["demo-0", "remember.optimized", "0"]])
        replies[0]({value: "2"})
        verify(!button.enabledValue)
        compare(button.text, button.title)
        const savedControls = {optimized: 0}
        for (const [revision, state] of [[2, "sent"], [3, "unconfirmed"]]) {
            const pendingEdits = {optimized: {value: 0, state}}
            report({revision, savedControls, device: {settings, pendingEdits}})
            verify(!button.enabledValue)
            compare(button.text, state === "sent" ? button.title : button.title + " · " + bridge.translate("unconfirmed"))
        }
        report({revision: 4, savedControls, device: {settings, pendingEdits: {}}})
        verify(button.enabledValue, "A fresh Reading can repeat the previous value")
        compare(button.text, bridge.translate("Optimized charge limit"))
        bridge.publish(test, {status: "offline", current: "demo-0", revision: 5})
        report({revision: 6, savedControls, device: {settings: {swipe: 1}, pendingEdits: {}}})
        open("Hardware", "swipe")
        verify(!button.visible)
        report({revision: 7, savedControls, device: {settings, pendingEdits: {}}})
        verify(button.visible && button.enabledValue)
        report({revision: 8, device: {settings: {swipe: 1}, pendingEdits: {}}})
        verify(!button.visible)
        compare(commands.length, 1)
    }

    function test_device_toggle_reset_data() {
        return [
            {tag: "allowOff-restart", section: "Audio", key: "allowOff", revision: 1},
            {tag: "allowOff-downgrade", section: "Audio", key: "allowOff"},
            {tag: "optimized-restart", section: "Hardware", key: "optimized", revision: 1},
            {tag: "optimized-downgrade", section: "Hardware", key: "optimized"}
        ]
    }

    function test_device_toggle_reset(data) {
        report({revision: 42, device: {pendingEdits: {}}})
        const button = open(data.section, data.key)
        const label = button.text
        mouseClick(button)
        replies[0]({value: "43"})
        verify(button.enabledValue)
        compare(button.text, button.title)
        report({revision: data.revision, device: {pendingEdits: data.revision ? {} : undefined}})
        verify(!button.enabledValue)
        compare(button.text, label)
        compare(commands, [["demo-0", "remember." + data.key, "1"]])
    }

    function test_allow_off_feedback_uses_pending_edits() {
        const settings = {allowOff: 1, mode: 3}
        const sent = {allowOff: 1}
        const pendingEdits = {allowOff: {value: 1, state: "sent"}}
        report({revision: 2, modes: [3, 2], device: {settings, sent, pendingEdits}})
        const feedback = findChild(panel, "listeningFeedback")
        compare(feedback.text, bridge.translate("AirPods haven’t confirmed that Off mode is available."))
        // A matching Reading ends the edit even if the service still restricts Off.
        report({revision: 3, modes: [3, 2], device: {settings, sent, pendingEdits: {}}})
        compare(feedback.text, "")
        verify(!findChild(panel, "mode1").enabled)
        const button = open("Audio", "allowOff")
        verify(button.enabledValue)
        compare(button.text, bridge.translate("Allow Off Mode"))
        compare(commands.length, 0)
    }

    function test_allow_off_snapshot_before_reply() {
        report({revision: 1})
        const button = open("Audio", "allowOff")
        mouseClick(button)
        report({revision: 3, device: {settings: {allowOff: 0}, pendingEdits: {}, sent: {allowOff: 1}}})
        compare(bridge.settings.allowOff, 0)
        verify(button.enabledValue)
        replies[0]({value: "2"})
        verify(!button.enabledValue)
        compare(button.text, bridge.translate("Allow Off Mode"))
        mouseClick(button)
        replies[1]({isError: true, error: {message: "Command failed"}})
        verify(!button.enabledValue)
        compare(commands.map(args => args[2]), ["1", "1"])
    }

    function test_reverse_without_pending_edits() {
        const one = open("Audio", "one")
        mouseClick(one)
        replies[0]({isError: false, value: "ok"})
        function snapshot(value) {
            report({savedControls: {one: value}, device: {settings: {one: 0}, sent: {one: value}}})
        }
        snapshot(1)
        verify(one.enabledValue)
        compare(one.text, one.title)
        tryVerify(() => one.text.endsWith(bridge.translate("unconfirmed")), 5500)
        compare(one.Accessible.description, bridge.translate("Reconnect your AirPods to check noise cancellation with one AirPod."))
        snapshot(1)
        verify(one.enabledValue && one.text.endsWith(bridge.translate("unconfirmed")))
        mouseClick(one)
        compare(commands, [["demo-0", "remember.one", "1"], ["demo-0", "remember.one", "0"]])
        snapshot(0)
        replies[1]({isError: false, value: "ok"})
        verify(!one.enabledValue)
        compare(one.text, one.title)
        report()
        compare(one.text, bridge.translate("Noise Cancellation with One AirPod"))
        compare(commands.length, 2)
    }

    function test_refresh_unconfirmed_controls() {
        const pendingEdits = {swipe: {value: 0, state: "unconfirmed"}}
        const page = open("Hardware", "swipe").parent
        const button = findChild(page, "refreshOne")
        // An older service would reject the refresh.
        report({canRefreshOne: false, device: {pendingEdits}})
        verify(!button.visible)
        report({canRefresh: false, canRefreshOne: false, device: {pendingEdits}})
        verify(!button.visible)
        report({canRefresh: true, canRefreshOne: false, device: {pendingEdits}})
        tryVerify(() => button.visible && button.enabled && button.width > 0)
        waitForRendering(button, 150)
        mouseClick(button)
        compare(commands, [["demo-0", "refreshOne", "1"]])
        replies[0]({value: "4"})
        report({revision: 4, status: "starting"})
        verify(!button.visible)
        report({revision: 5, canRefresh: false, device: {settings: {swipe: 0}}})
        const swipe = open("Hardware", "swipe")
        verify(!swipe.enabledValue && !button.visible)
        compare(swipe.text, bridge.translate("Swipe for volume"))
    }

    function test_refresh_one_only_on_a_service_that_offers_it() {
        const one = open("Audio", "one")
        const button = findChild(panel, "refreshOne")
        const device = {settings: {one: 0}, pendingEdits: {one: {value: 1, state: "unconfirmed"}}}
        report({device})
        verify(!button.visible)
        report({device, canRefreshOne: true})
        tryVerify(() => button.visible && button.enabled && button.width > 0)
        waitForRendering(button, 150)
        compare(one.Accessible.description, bridge.translate("Refresh the controls to check this setting."))
        mousePress(button)
        verify(button.pressed)
        report({device, canRefreshOne: true, current: "demo-1"})
        mouseRelease(button)
        compare(commands.length, 0)
        mouseClick(open("Audio", "refreshOne"))
        compare(commands, [["demo-1", "refreshOne", "1"]])
        replies[0]({value: "4"})
        report({current: "demo-1", revision: 4, status: "starting"})
        verify(!button.visible)
        report({current: "demo-1", revision: 5, device: {settings: {one: 1}}})
        verify(open("Audio", "one").enabledValue)
        verify(!button.visible)
        compare(commands.length, 1)
    }

    function test_unconfirmed_audio_choices() {
        const savedControls = {allowOff: 0, one: 0}
        const model = {number: "A3047", controls: ["allowOff", "one"]}
        const settings = {one: 0}
        report({revision: 1, savedControls, device: {model, settings, pendingEdits: {allowOff: {value: 0, state: "sent"}}}})
        const off = open("Audio", "allowOff")
        const one = findChild(panel, "one")
        function publish(revision, value, state) {
            const pendingEdits = {one: {value, state}, allowOff: {value: 0, state}}
            report({revision, savedControls, device: {model, settings, pendingEdits}})
        }
        mouseClick(one)
        publish(2, 1, "sent")
        replies[0]({value: "2"})
        mouseClick(one)
        publish(3, 0, "sent")
        replies[1]({value: "3"})
        const buttons = [off, one]
        for (const button of buttons) compare(button.text, button.title)
        const hint = bridge.translate("To use it, select ANC under Noise Control.")
        compare(one.Accessible.description, hint)
        publish(4, 0, "unconfirmed")
        compare(one.Accessible.description, bridge.translate("Reconnect your AirPods to check noise cancellation with one AirPod."))
        report(Object.assign({}, bridge.state, {revision: 5, volume: 70}))
        verify(buttons.every(button => button.text.endsWith(bridge.translate("unconfirmed"))))
        verify(buttons.every(button => !button.enabledValue))
        compare(commands, [["demo-0", "remember.one", "1"], ["demo-0", "remember.one", "0"]])

        // The fresh report for one matches its old reading. The report for allowOff disagrees.
        report({revision: 6, savedControls, device: {model, settings: {one: 0, allowOff: 1}, pendingEdits: {}}})
        compare(one.text, bridge.translate("Noise Cancellation with One AirPod"))
        compare(off.text, bridge.translate("Allow Off Mode"))
        verify(!one.enabledValue && off.enabledValue)
        compare(one.Accessible.description, hint)
        compare(commands.length, 2)
    }

    function test_restart_cancels_held_mic_picker_data() {
        return [{tag: "keyboard"}, {tag: "pointer", mouse: true}]
    }
    function test_restart_cancels_held_mic_picker(data) {
        const device = {model: {number: "A3063", controls: ["microphone"]}}
        report({revision: 42, hdMic: "off", device})
        const picker = open("Audio", "micPicker")
        const menu = findChild(panel, "micOptions")
        picker.forceActiveFocus(Qt.TabFocusReason)
        if (data.mouse) mousePress(picker)
        else keyPress(Qt.Key_Space)
        verify(picker.pressed)
        report({revision: 1, hdMic: "off", device})
        if (data.mouse) mouseRelease(picker)
        else keyRelease(Qt.Key_Space)
        verify(!menu.visible)
        mouseClick(picker)
        tryCompare(menu, "opened", true)
        menu.close()
    }

    function test_restart_cancels_held_action_data() {
        return [
            {tag: "deleteProfile", page: "Profiles"},
            {tag: "applyProfile", page: "Profiles"},
            {tag: "saveProfile", page: "Profiles"},
            {tag: "detectApp", page: "Profiles"},
            {tag: "removeRule", page: "Profiles"},
            {tag: "output", page: "Audio"},
            {tag: "forgetHD", page: "Audio"},
            {tag: "clearHistory", page: "History", mouse: true},
            {tag: "serialToggle", page: "Diagnostics"}
        ]
    }
    function test_restart_cancels_held_action(data) {
        function snapshot(revision) {
            report({revision, modes: [2, 3], profiles: [{settings: {mode: 2}, app: "org.example.Music"}],
                    volume: 60, rememberedHD: "stereo", history: {unavailable: true}})
        }
        snapshot(42)
        const button = open(data.page, data.tag)
        button.forceActiveFocus(Qt.TabFocusReason)
        if (data.mouse) mousePress(button)
        else keyPress(Qt.Key_Space)
        verify(button.pressed)
        snapshot(1)
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        compare(commands.length, 0)
        if (data.tag === "clearHistory") {
            const dialog = findChild(panel, "confirmHistory")
            verify(!dialog.visible)
            mouseClick(button)
            tryCompare(dialog, "opened", true)
            compare(commands.length, 0)
            mouseClick(findChild(dialog, "eraseHistory"))
            tryCompare(dialog, "visible", false)
            compare(commands, [["demo-0", "clearHistory", "1"]])
            return
        }
        mouseClick(button)
        compare(commands.length, 1)
    }

    function test_apply_profile_over_pending_personal_volume() {
        const profiles = [{settings: {mode: 2, personal: 1}}]
        function publish(revision, value) {
            const pendingEdits = {personal: {value, state: "sent"}}
            report({revision, profiles, modes: [2, 3, 4], savedControls: {personal: 0}, device: {pendingEdits}})
        }
        publish(41, 0)
        const apply = open("Profiles", "applyProfile")
        verify(apply.enabled)
        mouseClick(apply)
        compare(commands, [["demo-0", "profileApply", "1"]])
        replies[0]({value: "42"})

        mouseClick(findChild(panel, "preferences"))
        const personal = open("Audio", "personal")
        verify(!personal.enabledValue)
        compare(personal.text, personal.title)
        publish(42, 1)
        verify(personal.enabledValue)
        compare(personal.text, personal.title)
        compare(commands.length, 1)
    }

    function test_unconfirmed_mode_disables_save_and_pin_but_keeps_apply_and_unpin() {
        const profiles = [{settings: {mode: 2}}]
        const unconfirmed = {mode: {value: 2, state: "unconfirmed"}}
        report({revision: 1, profiles, modes: [2, 3, 4], device: {settings: {mode: 3}, pendingEdits: unconfirmed}})
        const apply = open("Profiles", "applyProfile")
        const save = findChild(panel, "saveProfile")
        verify(!save.enabled)
        verify(apply.enabled)
        mouseClick(findChild(panel, "preferences"))
        open("Audio", "personal")
        const restore = findChild(panel, "restore")
        verify(!restore.enabled)
        report({revision: 2, restore: true, profiles, modes: [2, 3, 4],
                device: {settings: {mode: 3}, pendingEdits: unconfirmed}})
        verify(restore.enabled)
        report({revision: 3, profiles, modes: [2, 3, 4], device: {settings: {mode: 2}, pendingEdits: {}}})
        verify(restore.enabled)
        mouseClick(findChild(panel, "preferences"))
        verify(open("Profiles", "saveProfile").enabled)
        // Older services without pendingEdits.mode still gate save and pin on top-level pending.
        report({revision: 4, profiles, modes: [2, 3, 4], pending: 3, device: {settings: {mode: 2}}})
        verify(!findChild(panel, "saveProfile").enabled)
        mouseClick(findChild(panel, "preferences"))
        open("Audio", "personal")
        verify(restore.visible && !restore.enabled)
        report({revision: 5, profiles, modes: [2, 3, 4], pending: null, device: {settings: {mode: 2}}})
        verify(restore.enabled)
        mouseClick(findChild(panel, "preferences"))
        verify(open("Profiles", "saveProfile").enabled)
    }

    function test_partial_pinned_reconnect() {
        const model = {number: "A3048", controls: ["mode", "personal", "level", "conversation"]}
        const settings = {mode: 3, personal: 1, level: 0, conversation: 0}
        report({revision: 1, restore: true, device: {model, settings, pendingEdits: {}}})
        bridge.publish(test, {revision: 2, status: "offline", current: "demo-0"})
        const pendingEdits = {personal: {value: 1, state: "sent"}, conversation: {value: 0, state: "sent"},
                              level: {value: 0, state: "sent"}}
        report({revision: 3, restore: true, device: {model, settings: {mode: 3}, pendingEdits}})
        const slider = findChild(panel, "noiseAllowed")
        const personal = open("Audio", "personal")
        verify(findChild(panel, "restore").enabledValue)
        verify(personal.enabledValue)
        compare(personal.text, personal.title)
        compare(slider.value, 0)
        compare(bridge.conversation.value, 0)
        compare(bridge.conversation.label, bridge.translate("Conversation Awareness"))
        verify(!bridge.isDefault("level"))
        report({revision: 4, current: "demo-1", device: {model, settings: {mode: 3}, pendingEdits: {}}})
        verify(!findChild(panel, "restore").enabledValue)
        verify(!personal.enabledValue && bridge.isDefault("personal"))
        compare(slider.value, 50)
        verify(bridge.conversation.label.endsWith(bridge.translate("widget default")))
        report({revision: 5, restore: true, device: {model, pendingEdits: {},
                                                  settings: {mode: 3, personal: 0, level: 40, conversation: 1}}})
        compare(personal.text, bridge.translate("Personalized Volume"))
        verify(!personal.enabledValue)
        compare(slider.value, 40)
        compare(bridge.conversation.value, 1)
        compare(commands, [])
    }

    function test_allow_off_on_older_service() {
        const device = {settings: {}, sent: {allowOff: 0}}
        report({device})
        const off = open("Audio", "allowOff")
        compare(off.text, off.title)
        tryVerify(() => off.text.endsWith(bridge.translate("unconfirmed")), 5500)
        mouseClick(off)
        compare(commands, [["demo-0", "remember.allowOff", "1"]])
        report({device: {settings: {}, sent: {allowOff: 1}}})
        replies[0]({value: "ok"})
        verify(off.enabledValue)
        compare(off.text, off.title)
        report({current: "demo-1", device})
        compare(off.text, off.title)
        bridge.publish(test, {status: "offline", current: "demo-1"})
        report({current: "demo-1", savedControls: {allowOff: 0}, device: {settings: {}}})
        verify(!off.enabledValue && off.text.endsWith(bridge.translate("saved")))
        compare(commands.length, 1)
    }

    function test_empty_pending_edits_keep_the_default_menu() {
        const model = {number: "A3048", controls: ["one"]}
        report({revision: 2, device: {model, settings: {}, pendingEdits: {}, sent: {one: 0}}})
        const button = open("Audio", "one")
        verify(button.text.endsWith(bridge.translate("widget default")))
        mouseClick(button)
        compare(commands, [])
        const menu = findChild(button, "toggleOptions")
        tryCompare(menu, "opened", true)
        menu.close()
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
        verify(button.enabledValue)
        compare(button.text, button.title)
        report({device: {settings: {one: 1}}})
        verify(button.enabledValue)
        compare(button.text, button.title)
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
        compare(button.text, "Volume personalizzato")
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
        if (data.tag === "reconnect") bridge.publish(test, {status: "offline", current: data.pair})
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

    function test_conversation_options_explain_when_they_apply() {
        report({duckMode: 0, duck: 25, device: {settings: {conversation: 0}}})
        const mode = open("Audio", "duckMode")
        const volume = findChild(panel, "duck")
        const hint = findChild(panel, "conversationHint")
        verify(hint?.visible, "Explain how to enable Conversation Awareness")
        verify(hint.text.includes(bridge.translate("Conversation Awareness")))
        verify(volume.enabled)
        compare(volume.displayText, "25%")
        verify(mode.Accessible.description.includes(mode.displayText))
        verify(mode.Accessible.description.includes(hint.text))

        report({duckMode: 0, duck: 25, device: {settings: {conversation: 1}}})
        verify(!hint.visible)
        compare(mode.Accessible.description, mode.displayText)

        // A second pair can offer Pause playback before its first Reading.
        report({current: "demo-1", duckMode: 2})
        open("Audio", "duckResume")
        verify(hint.visible)
        report({current: "demo-1", device: {model: {number: "A2096", controls: ["mode"]}}})
        verify(!hint.visible)
        compare(commands, [])
    }

    function test_volume_menu_follows_conversation_mode_data() {
        return [{tag: "cap to relative", from: 0, to: 1}, {tag: "relative to cap", from: 1, to: 0},
                {tag: "pause", from: 0, to: 2}]
    }

    function test_volume_menu_follows_conversation_mode(data) {
        report({revision: 10, duckMode: data.from, duck: 25})
        const limit = open("Audio", "duck")
        limit.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(limit.popup, "opened", true)
        keyClick(Qt.Key_Down)
        report({revision: 11, duckMode: data.from, duck: 25, volume: 60})
        verify(limit.popup.visible)
        report({revision: 12, duckMode: data.to, duck: 25})
        keyClick(Qt.Key_Return)
        compare(commands, [])
        tryCompare(limit.popup, "visible", false)
        compare(limit.currentIndex, 2)
    }

    function test_volume_waits_for_conversation_mode_data() {
        return [{tag: "reply first"}, {tag: "snapshot first", waitFirst: true},
                {tag: "leave pause", waitFirst: true, from: 2}, {tag: "legacy", legacy: true},
                {tag: "pause", pause: true}, {tag: "rejected", reject: true}]
    }

    function test_volume_waits_for_conversation_mode(data) {
        report({revision: data.legacy ? undefined : 10, duckMode: data.from ?? 0, duck: 25})
        const mode = open("Audio", "duckMode")
        const limit = findChild(panel, "duck")
        const next = data.pause ? 2 : 1
        mode.activated(next)
        compare(mode.currentIndex, next)
        verify(!limit.enabled)
        if (data.reject) replies[0]({isError: true, error: {message: "Could not save settings"}})
        else if (data.legacy) {
            replies[0]({value: "ok"})
            report({duckMode: 0, duck: 25})
            verify(!limit.enabled)
            report({duckMode: next, duck: 25})
        } else if (data.waitFirst) {
            report({revision: 12, duckMode: next, duck: 25})
            verify(limit.visible)
            verify(!limit.enabled)
            replies[0]({value: "12"})
        } else {
            replies[0]({value: "12"})
            report({revision: 11, duckMode: 0, duck: 25})
            verify(!limit.enabled)
            report({revision: 12, duckMode: next, duck: 25})
        }
        compare(commands, [["demo-0", "duckMode", String(next)]])
        if (data.pause) {
            verify(!limit.visible)
            return
        }
        verify(limit.enabled)
        limit.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Down)
        compare(commands[1], ["demo-0", "duck", "40"])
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

    function test_proximity_before_identification_data() {
        return [{tag: "restart", revision: 1}, {tag: "reconnect", revision: 43},
                {tag: "headphones", revision: 43, headphones: true}]
    }
    function test_proximity_before_identification(data) {
        report({revision: 42, sessionRevision: 40})
        const button = open("Nearby", "proximity")
        button.forceActiveFocus(Qt.TabFocusReason)
        keyPress(Qt.Key_Space)
        verify(button.pressed)
        const device = data.headphones ? {headphones: true} : {model: null, settings: {}}
        report({revision: data.revision, sessionRevision: data.revision, device})
        keyRelease(Qt.Key_Space)
        compare(commands, [])
        verify(button.visible && button.width > 0)
        button.Accessible.toggleAction()
        compare(commands, [])
        verify(!button.enabled)
        report({revision: data.revision + 1, sessionRevision: data.revision})
        verify(button.enabled)
        button.Accessible.toggleAction()
        compare(commands, [["demo-0", "proximity", "1"]])
    }

    function test_revoke_proximity_before_identification() {
        const device = {model: null, settings: {}}
        report({revision: 42, proximity: true, device})
        panel.preferences = true
        const menu = findChild(panel, "openNearby")
        verify(menu.visible && menu.enabled)
        const button = open("Nearby", "proximity")
        button.Accessible.toggleAction()
        verify(!button.enabled)
        replies[0]({isError: true, error: {message: "Could not save settings"}})
        verify(button.enabled && button.enabledValue)
        compare(bridge.lastError, "Could not save settings")
        button.Accessible.toggleAction()
        replies[1]({value: "43"})
        compare(bridge.lastError, "")
        button.Accessible.toggleAction()
        compare(commands, [["demo-0", "proximity", "0"], ["demo-0", "proximity", "0"]])
        report({revision: 43, proximity: false, device})
        verify(button.visible && !button.enabled)
        findChild(panel, "preferences").clicked()
        verify(!menu.visible)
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
        return [{tag: "in-order", first: 1, last: 2}, {tag: "late-off", first: 2, last: 1},
                {tag: "off snapshot before reply", first: 1, last: 2, earlyOff: true},
                {tag: "external opt-in after early off", first: 1, last: 2, earlyOff: true, external: true},
                {tag: "revision", first: 1, last: 2, versioned: true},
                {tag: "late-off-revision", first: 2, last: 1, versioned: true}]
    }

    function test_reverse_proximity(data) {
        const reply = i => replies[i]({value: data.versioned ? String(42 + i) : "ok"})
        report({revision: data.versioned ? 41 : undefined, proximity: true, autoConnect: false})
        const option = open("Nearby", "autoConnect")
        const proximity = findChild(panel, "proximity")
        mouseClick(option)
        reply(0)
        mouseClick(proximity)
        mouseClick(proximity)
        compare(commands[2], ["demo-0", "proximity", "1"])
        if (data.earlyOff) report({proximity: false, autoConnect: false})
        reply(data.first)
        verify(!option.enabled)
        reply(data.last)
        // Wait can skip both the autoConnect update and the proximity off state.
        report({revision: data.versioned ? 44 : undefined, proximity: true, autoConnect: false})
        verify(option.enabled && !option.enabledValue)
        if (data.versioned || data.external) {
            // Another client can enable the option once the reset is visible.
            report({revision: data.versioned ? 45 : undefined, proximity: true, autoConnect: true})
            verify(option.enabledValue)
            return
        }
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

    // The first snapshot can arrive before the panel loads (#162).
    Component { id: nearbyPage; Pods.Nearby {} }
    function test_load_with_proximity_on() {
        failOnWarning(/Binding loop/)
        report({proximity: true, autoConnect: true})
        const page = createTemporaryObject(nearbyPage, test, {api: bridge})
        verify(findChild(page, "lidPopup").enabled)
        verify(findChild(page, "autoConnect").enabledValue)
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
        if (data.tag === "reconnect") bridge.publish(test, {status: "offline", current: data.pair})
        report({current: data.pair})
        mouseClick(open("Nearby", "proximity"))
        replies[0]({isError: true, error: {message: "Device changed"}})
        compare(commands[1], [data.pair, "proximity", "1"])
        verify(button.enabledValue)
    }

    function test_reverse_from_widget_default_before_wait_data() {
        return [
            {tag: "in-flight enable", choice: 0, first: "1", second: "0"},
            {tag: "waiting enable", choice: 0, first: "1", second: "0", reply: true},
            {tag: "waiting disable", choice: 1, first: "0", second: "1", reply: true}
        ]
    }

    function test_reverse_from_widget_default_before_wait(data) {
        report({device: {settings: {}}})
        const button = open("Audio", "one")
        mouseClick(button)
        const options = findChild(button, "toggleOptions")
        tryCompare(options, "opened", true)
        verify(waitForPolish(options.contentItem))
        mouseClick(options.itemAt(data.choice))
        tryCompare(options, "visible", false)
        compare(commands, [["demo-0", "remember.one", data.first]])
        if (data.reply) replies[0]({value: String(bridge.revision + 2)})
        // Before Wait catches up, clicking again must reverse the choice instead of reopening the menu.
        mouseClick(button)
        verify(!options.visible)
        compare(commands, [["demo-0", "remember.one", data.first],
                           ["demo-0", "remember.one", data.second]])
    }

    function test_held_default_toggle_cancels_when_off_reading_arrives() {
        report({device: {settings: {}}})
        const button = open("Audio", "one")
        verify(button.asksChoice && !button.enabledValue)
        mousePress(button)
        verify(button.pressed)
        report({device: {settings: {one: 0}}})
        mouseRelease(button)
        compare(commands, [])
        // A new click now enables the setting normally.
        mouseClick(button)
        compare(commands, [["demo-0", "remember.one", "1"]])
    }
}
