import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "HdStereo"
    when: windowShown
    visible: true
    width: 335
    height: 500

    readonly property var failure: ({isError: true, error: {message: "Command failed"}})
    ToggleBridge { id: bridge }
    Pods.Microphone { id: mic; api: bridge; width: parent.width }

    function init() {
        bridge.commands = []
        bridge.replies = []
        bridge.publish(test, {status: "ready", current: "first", device: {model: {}}, hdMic: "off"})
    }

    function cleanup() {
        bridge.publish(test, {status: "offline"})
        tryCompare(findChild(mic, "micOptions"), "visible", false)
    }

    function chooseHD() {
        mouseClick(openHD())
        tryCompare(findChild(mic, "micOptions"), "visible", false)
        verify(waitForPolish(mic))
    }

    function openHD() {
        const menu = findChild(mic, "micOptions")
        verify(waitForPolish(mic))
        mouseClick(findChild(mic, "micPicker"))
        tryCompare(menu, "opened", true)
        verify(waitForPolish(menu.contentItem))
        const hd = findChild(menu, "hdMic")
        verify(hd.visible)
        return hd
    }

    function test_menu_opens_from_accessibility() {
        const picker = findChild(mic, "micPicker")
        compare(picker.Accessible.role, Accessible.ButtonMenu)
        picker.Accessible.pressAction()
        tryCompare(findChild(mic, "micOptions"), "opened", true)
        findChild(mic, "hdMic").Accessible.pressAction()
        tryCompare(findChild(mic, "micOptions"), "visible", false)
        verify(findChild(mic, "keepStereo").visible)
        verify(findChild(mic, "plainHD").visible)
        compare(bridge.commands, [])
    }

    function test_startup_timeout_data() {
        return [{tag: "saved", language: 1, saved: "stereo", message: "waiting for audio", button: "keepStereo"},
                {tag: "session", language: 2, saved: null, message: "in attesa dell’audio", button: "plainHD"}]
    }

    function test_startup_timeout(data) {
        const state = {status: "ready", current: "first", device: {model: {number: "A2031", controls: ["microphone"]}},
                       language: data.language, rememberedHD: data.saved, hdMic: "failed"}
        bridge.publish(test, state)
        const status = findChild(mic, "micStatus")
        const generic = status.text
        verify(generic.includes("PipeWire"))
        bridge.publish(test, Object.assign({}, state, {hdMicError: "noAudio"}))
        verify(status.visible && !bridge.micEnabled && !bridge.capturing)
        verify(status.text.includes(data.message) && status.text.includes("Bluetooth"), status.text)
        const retry = findChild(mic, "retryHD")
        verify(retry.visible && retry.enabled)
        verify(waitForPolish(mic))
        mouseClick(retry)
        verify(!retry.visible && !status.visible)
        compare(findChild(mic, "rememberHD").enabledValue, !!data.saved)
        compare(bridge.commands, [])
        verify(waitForPolish(mic))
        mouseClick(findChild(mic, data.button))
        compare(bridge.commands, [data.saved ? ["first", "rememberHD", "2"] : ["first", "sessionHD", "1"]])
        bridge.publish(test, Object.assign({}, state, {hdMic: "active"}))
        verify(!retry.visible && bridge.capturing)
        bridge.publish(test, state)
        compare(status.text, generic)
        verify(!retry.visible)
    }

    function test_retry_closes_on_session_change() {
        const failed = Object.assign({}, bridge.state, {revision: 42, hdMic: "failed", hdMicError: "noAudio", rememberedHD: "stereo"})
        const retry = findChild(mic, "retryHD")
        const second = Object.assign({}, failed, {current: "second"})
        const restart = Object.assign({}, failed, {revision: 1})
        for (const change of [second, restart, {current: "first", status: "offline", revision: 43}]) {
            bridge.publish(test, failed)
            verify(waitForPolish(mic))
            mouseClick(retry)
            verify(mic.choosing)
            bridge.publish(test, change)
            verify(!mic.choosing)
            compare(retry.visible, change.status === "ready")
            bridge.publish(test, Object.assign({}, change, {status: "ready", hdMic: "ready", device: failed.device}))
            verify(!retry.visible && !mic.choosing)
        }
        compare(bridge.commands, [])
    }

    function test_battery_tooltip_on_service_loss_with_language_override() {
        const offline = bridge.translate("Open PlasmaPods")
        const language = bridge.italian ? 1 : 2
        const device = {model: {controls: ["microphone"]}, levels: [77, 63, 50]}
        bridge.publish(test, {status: "ready", current: "first", language, hdMic: "ready", device})
        verify(bridge.batteryTooltip.includes("77%"))
        failOnWarning(/TypeError/)
        bridge.publish(test, null)
        compare(bridge.batteryTooltip, offline)
    }

    function test_default_side() {
        bridge.publish(test, {status: "ready", current: "first", language: 2, hdMic: "ready", revision: 1,
                              device: {model: {controls: ["microphone"]}, pendingEdits: {}}})
        compare(findChild(mic, "micPicker").text, "Automatico · HD")
        compare(findChild(mic, "micLabel").text, "Microfono · predefinito")
        openHD()
        const automatic = findChild(mic, "micSide0")
        verify(automatic.checked)
        compare(bridge.commands, [])
        mouseClick(automatic)
        compare(bridge.commands, [["first", "microphone", "0"]])
    }

    function test_saved_and_reported_side() {
        const model = {controls: ["microphone"]}
        bridge.publish(test, {status: "ready", current: "first", language: 2, hdMic: "off",
                              revision: 1, microphoneSide: 1, device: {model, pendingEdits: {}}})
        const label = findChild(mic, "micLabel")
        const picker = findChild(mic, "micPicker")
        compare(picker.text, "Destro")
        compare(label.text, "Microfono · salvato")
        const pendingEdits = {microphone: {value: 1, state: "sent"}}
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 2, device: {model, pendingEdits}}))
        compare(label.text, "Microfono · inviato")
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 3, device: {model, pendingEdits: {}, settings: {microphone: 2}}}))
        compare(picker.text, "Sinistro")
        compare(label.text, "Microfono")
        openHD()
        const left = findChild(mic, "micSide2")
        const right = findChild(mic, "micSide1")
        verify(left.checked && !right.checked)
        compare(right.text, "Destro · salvato")
        compare(left.text, "Sinistro")
        mouseClick(left)
        compare(bridge.commands, [["first", "microphone", "2"]])
    }

    function selectSide(index) {
        openHD()
        mouseClick(findChild(mic, "micSide" + index))
        tryCompare(findChild(mic, "micOptions"), "visible", false)
    }

    function test_reverse_side_data() {
        return [{tag:"pending"}, {tag:"accepted"}, {tag:"rejected"}, {tag:"missing", missing:true}]
    }

    function test_reverse_side(data) {
        const model = {controls:["microphone"]}
        function reading(side, revision) {
            const settings = side === undefined ? {} : {microphone:side}
            bridge.publish(test, {status:"ready", current:"first", hdMic:"off", revision,
                                 microphoneSide:side ?? 0, device:{model, settings, pendingEdits:{}}})
        }
        reading(data.missing ? undefined : 0, 1)
        const picker = findChild(mic, "micPicker")
        selectSide(1)
        if (data.tag !== "pending") bridge.replies[0]({value: "2"})
        selectSide(0)
        compare(bridge.commands, [["first", "microphone", "1"], ["first", "microphone", "0"]])
        const rejected = data.tag === "rejected"
        bridge.replies[1](rejected ? failure : {value: "4"})
        reading(1, 3)
        if (data.tag === "pending") bridge.replies[0]({value: "2"})
        compare(picker.text, bridge.translate(rejected ? "Right" : "Automatic"))
        if (rejected) {
            selectSide(0)
            bridge.replies[2]({value: "4"})
        }
        reading(0, 5)
        compare(picker.text, bridge.translate("Automatic"))
        selectSide(0)
        compare(bridge.commands.length, rejected ? 3 : 2)
    }

    function test_side_session_data() {
        return [
            {tag: "switch", pair: "second", revision: 44},
            {tag: "reconnect", revision: 45},
            {tag: "restart", revision: 1, accepted: true},
            {tag: "downgrade", accepted: true}
        ]
    }

    function test_side_session(data) {
        const model = {controls: ["microphone"]}
        const settings = {microphone: 0}
        const state = {status: "ready", current: "first", hdMic: "off", microphoneSide: 0,
                       revision: 42, device: {model, settings, pendingEdits: {}}}
        bridge.publish(test, state)
        const picker = findChild(mic, "micPicker")
        selectSide(2)
        if (data.accepted) bridge.replies[0]({value: "43"})
        compare(picker.text, bridge.translate("Left"))
        if (data.tag === "reconnect") bridge.publish(test, {status: "offline", current: "first", revision: 44})
        const current = data.pair ?? "first"
        bridge.publish(test, Object.assign({}, state, {current, revision: data.revision,
            device: data.revision ? state.device : {model, settings}}))
        compare(picker.text, bridge.translate("Automatic"))
        compare(findChild(mic, "micLabel").text, bridge.translate("Microphone"))
        selectSide(1)
        if (!data.accepted) bridge.replies[0](failure)
        compare(picker.text, bridge.translate("Right"))
        compare(bridge.commands, [["first", "microphone", "2"], [current, "microphone", "1"]])
    }

    function test_retry_unsaved_side_after_expiry() {
        const model = {controls: ["microphone"]}
        const state = {status: "ready", current: "first", hdMic: "off", microphoneSide: null,
                       error: "Could not save settings"}
        function publish(revision, status) {
            const pendingEdits = {microphone: {value: 2, state: status}}
            bridge.publish(test, Object.assign({}, state, {revision, device: {model, pendingEdits}}))
        }
        publish(2, "sent")
        selectSide(2)
        compare(bridge.commands, [])
        publish(3, "unconfirmed")
        selectSide(2)
        compare(bridge.commands, [["first", "microphone", "2"]])
    }

    function test_missing_side_reading() {
        const model = {controls:["microphone"]}
        const state = {status:"ready", current:"first", hdMic:"off", revision:1, device:{model, pendingEdits:{}}}
        bridge.publish(test, state)
        const label = findChild(mic, "micLabel")
        const picker = findChild(mic, "micPicker")
        selectSide(2)
        bridge.replies[0]({value: "2"})
        verify(label.text.endsWith(bridge.translate("sent")))
        compare(picker.text, bridge.translate("Left"))
        const pendingEdits = {microphone: {value: 2, state: "unconfirmed"}}
        bridge.publish(test, Object.assign({}, state, {revision: 3, microphoneSide: 2, device: {model, pendingEdits}}))
        compare(picker.text, bridge.translate("Left"))
        verify(label.text.endsWith(bridge.translate("unconfirmed")))
        // Saving the side does not prove that the AirPods received it.
        selectSide(2)
        compare(bridge.commands, [["first", "microphone", "2"], ["first", "microphone", "2"]])
        bridge.replies[1]({value: "4"})
        selectSide(2)
        compare(bridge.commands.length, 2)
        // A Reading settles the choice, so selecting it again sends nothing.
        bridge.publish(test, Object.assign({}, state, {revision: 5, microphoneSide: 2,
            device: {model, settings: {microphone: 2}, pendingEdits: {}}}))
        compare(label.text, bridge.translate("Microphone"))
        selectSide(2)
        compare(bridge.commands.length, 2)
    }

    // AirPods 2 and other models without studio recording never offer HD.
    function test_model_without_recording_data() {
        return [{tag: "sides", sides: true, saved: null, visible: true},
                {tag: "no sides", sides: false, saved: null, visible: false},
                {tag: "saved HD", sides: false, saved: "plain", visible: true},
                {tag: "unidentified", sides: false, saved: "plain", visible: true, model: null}]
    }

    function test_model_without_recording(data) {
        const model = data.model !== undefined ? data.model
            : {recording: false, controls: data.sides ? ["microphone"] : []}
        bridge.publish(test, {status: "ready", current: "first", hdMic: null, rememberedHD: data.saved,
                              device: {model, settings: {microphone: 0}}})
        compare(mic.visible, data.visible)
        if (!data.visible) return
        compare(findChild(mic, "micStatus").visible, false)
        compare(findChild(mic, "forgetHD").visible, !!data.saved)
        compare(findChild(mic, "micPicker").visible, data.sides)
        if (!data.sides) return
        const menu = findChild(mic, "micOptions")
        verify(waitForPolish(mic))
        mouseClick(findChild(mic, "micPicker"))
        tryCompare(menu, "opened", true)
        verify(!findChild(menu, "hdMic").visible)
        menu.close()
    }

    function test_profiles_data() {
        return [{tag: "AirPods 4", number: "A3053", sides: true},
                {tag: "AirPods Pro 2", number: "A3047", sides: true},
                {tag: "AirPods Pro 3", number: "A3063", sides: true},
                {tag: "AirPods Max 2", number: "A3454", sides: false}]
    }

    function test_profiles(data) {
        const model = {number: data.number, controls: data.sides ? ["microphone"] : []}
        bridge.publish(test, Object.assign({}, bridge.state, {device: {model: model, settings: {microphone: 0}}}))
        compare(mic.sides, data.sides)
        chooseHD()
        const choice = findChild(mic, "keepStereo")
        tryVerify(() => choice.visible && choice.enabled)
        verify(waitForPolish(mic))
        mouseClick(choice)
        compare(bridge.commands, [["first", "sessionHD", "2"]])
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "unmanaged"}))
        verify(bridge.micEnabled && !bridge.capturing)
    }

    function test_unknown_model() {
        bridge.publish(test, Object.assign({}, bridge.state, {device: {model: null}, hdMic: null}))
        verify(!mic.visible)
        compare(bridge.commands.length, 0)
    }

    function test_headset() {
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: null}))
        verify(mic.visible)
        verify(findChild(mic, "micStatus").visible)
        const hd = openHD()
        verify(!hd.enabled)
        hd.Accessible.pressAction()
        verify(!mic.choosing)
        compare(bridge.commands, [])
        findChild(mic, "micOptions").close()
    }

    function test_consent_data() {
        return [{tag: "stereo", button: "keepStereo", mode: 2},
                {tag: "plain", button: "plainHD", mode: 1}]
    }

    function test_consent(data) {
        chooseHD()
        compare(bridge.commands.length, 0)
        const choice = findChild(mic, data.button)
        tryVerify(() => choice.visible && choice.enabled)
        mouseClick(choice)
        compare(bridge.commands, [["first", "sessionHD", String(data.mode)]])
        verify(!choice.visible)
    }

    function test_keep_available_data() {
        return test_consent_data()
    }

    function test_keep_available(data) {
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        verify(remember && remember.visible && !remember.enabledValue)
        mouseClick(remember)
        verify(remember.enabledValue)
        mouseClick(findChild(mic, data.button))
        compare(bridge.commands, [["first", "rememberHD", String(data.mode)]])
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "active", rememberedHD: data.tag}))
        verify(bridge.capturing)
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "ready"}))
        verify(!bridge.capturing && bridge.micEnabled)
        const option = openHD()
        verify(option.checked)
        mouseClick(option)
        compare(bridge.commands[1], ["first", "hdMic", "0"])
    }

    function test_saved_choice_is_kept_when_enabling_again() {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "stereo"}))
        // The previous test ends with a menu click. Avoid a synthesized double click.
        wait(Qt.styleHints.mouseDoubleClickInterval)
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible)
        verify(remember.enabledValue)
        mouseClick(findChild(mic, "keepStereo"))
        compare(bridge.commands, [["first", "rememberHD", "2"]])
    }

    function test_session_choice_data() {
        return [{tag: "pending"}, {tag: "accepted"}, {tag: "rejected"}]
    }

    function test_session_choice(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "plain"}))
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        verify(remember.enabledValue)
        mouseClick(remember)
        mouseClick(findChild(mic, "keepStereo"))
        compare(bridge.commands, [["first", "sessionHD", "2"]])

        // Reopen before the service publishes the new preference.
        chooseHD()
        if (data.tag !== "pending") bridge.replies[0](data.tag === "accepted" ? {value: "2"} : failure)
        compare(remember.enabledValue, data.tag === "rejected")
        mouseClick(findChild(mic, "plainHD"))
        compare(bridge.commands[1], ["first", data.tag === "rejected" ? "rememberHD" : "sessionHD", "1"])
    }

    function test_edit_after_forget_data() {
        return [{tag: "late-failure"}, {tag: "forget-again"}]
    }

    function test_edit_after_forget(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "plain"}))
        chooseHD()
        const forget = findChild(mic, "forgetHD")
        const remember = findChild(mic, "rememberHD")
        mouseClick(forget)
        verify(!remember.enabledValue)
        mouseClick(remember)
        verify(remember.enabledValue)
        if (data.tag === "late-failure") {
            mouseClick(remember)
            bridge.replies[0](failure)
        } else {
            mouseClick(forget)
        }
        verify(!remember.enabledValue)
        mouseClick(findChild(mic, "keepStereo"))
        compare(bridge.commands[bridge.commands.length - 1], ["first", "sessionHD", "2"])
    }

    function test_forget_clears_remember_in_open_chooser() {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "plain"}))
        // The previous test ends with a menu click. Avoid a synthesized double click.
        wait(Qt.styleHints.mouseDoubleClickInterval)
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible)
        verify(remember.enabledValue)
        mouseClick(findChild(mic, "forgetHD"))
        compare(bridge.commands, [["first", "hdMic", "0"]])
        // Enabling before the daemon publishes the change must not save it again.
        verify(!remember.enabledValue)
        mouseClick(findChild(mic, "plainHD"))
        compare(bridge.commands[1], ["first", "sessionHD", "1"])
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: null}))
        verify(!remember.enabledValue)
    }

    function test_forget_reply_data() {
        return [{tag: "retry"}, {tag: "switch"}, {tag: "reconnect"}, {tag: "current"}]
    }

    function test_forget_reply(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {current: "demo-0", rememberedHD: "plain"}))
        const forget = findChild(mic, "forgetHD")
        forget.clicked()
        const original = bridge.state
        if (data.tag === "switch")
            bridge.publish(test, Object.assign({}, original, {current: "demo-1"}))
        if (data.tag === "reconnect") {
            bridge.publish(test, {status: "offline"})
            bridge.publish(test, original)
        }
        forget.clicked()
        const pair = data.tag === "switch" ? "demo-1" : "demo-0"
        compare(bridge.commands, [["demo-0", "hdMic", "0"], [pair, "hdMic", "0"]])
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible && !remember.enabledValue)
        const current = data.tag === "current"
        bridge.replies[current ? 1 : 0](failure)
        mouseClick(findChild(mic, "plainHD"))
        compare(bridge.commands[2], [pair, current ? "rememberHD" : "sessionHD", "1"])
    }

    function test_rejected_retry_keeps_accepted_opt_out_data() {
        return [{tag: "reply-first"}, {tag: "late-success"}, {tag: "legacy"}, {tag: "rejected-save"}]
    }

    function test_rejected_retry_keeps_accepted_opt_out(data) {
        const legacy = data.tag === "legacy"
        bridge.publish(test, Object.assign({}, bridge.state, {revision: legacy ? undefined : 10, rememberedHD: "plain"}))
        mouseClick(findChild(mic, "forgetHD"))
        if (data.tag !== "late-success") bridge.replies[0]({value: legacy ? "ok" : "12"})
        if (!legacy) bridge.publish(test, Object.assign({}, bridge.state, {revision: 11}))
        chooseHD()
        const save = data.tag === "rejected-save"
        if (save) mouseClick(findChild(mic, "rememberHD"))
        mouseClick(findChild(mic, "plainHD"))
        compare(bridge.commands[1], ["first", save ? "rememberHD" : "sessionHD", "1"])
        bridge.replies[1](failure)
        if (data.tag === "late-success") bridge.replies[0]({value: "12"})
        chooseHD()
        mouseClick(findChild(mic, "plainHD"))
        compare(bridge.commands[2], ["first", "sessionHD", "1"])
    }

    function test_newer_saved_mode_after_skipped_opt_out() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 10, rememberedHD: "plain"}))
        mouseClick(findChild(mic, "forgetHD"))
        bridge.replies[0]({value: "11"})
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        verify(!remember.enabledValue)
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 12, rememberedHD: "stereo"}))
        verify(remember.enabledValue)
    }

    function test_forget_holds_when_chooser_opens_before_update() {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "plain"}))
        wait(Qt.styleHints.mouseDoubleClickInterval)
        mouseClick(findChild(mic, "forgetHD"))
        compare(bridge.commands, [["first", "hdMic", "0"]])
        // The chooser opens before the daemon publishes the forgotten choice.
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible)
        verify(!remember.enabledValue)
        mouseClick(findChild(mic, "plainHD"))
        compare(bridge.commands[1], ["first", "sessionHD", "1"])
        // Still before the update: a session choice must not bring it back.
        const menu = findChild(mic, "micOptions")
        menu.close()
        tryCompare(menu, "opened", false)
        wait(Qt.styleHints.mouseDoubleClickInterval)
        chooseHD()
        tryVerify(() => remember.visible)
        verify(!remember.enabledValue)
        // Once published, a choice saved later shows again.
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: null}))
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "stereo"}))
        verify(remember.enabledValue)
    }

    function test_saved_choice_follows_the_selected_pair() {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "stereo"}))
        wait(Qt.styleHints.mouseDoubleClickInterval)
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible)
        verify(remember.enabledValue)
        bridge.publish(test, Object.assign({}, bridge.state, {current: "second", rememberedHD: null}))
        verify(!remember.visible && !remember.enabledValue)
        wait(Qt.styleHints.mouseDoubleClickInterval)
        chooseHD()
        tryVerify(() => remember.visible)
        verify(!remember.enabledValue)
        mouseClick(findChild(mic, "keepStereo"))
        compare(bridge.commands, [["second", "sessionHD", "2"]])
    }

    function test_mute_while_recording() {
        const mute = findChild(mic, "hdMicMute")
        const status = findChild(mic, "micStatus")
        const publish = changes => bridge.publish(test, Object.assign({}, bridge.state, changes))
        // An older service cannot mute.
        publish({revision: 10, hdMic: "active"})
        verify(!mute.visible && !bridge.micMuted)
        publish({hdMicMuted: false})
        verify(mute.visible && !mute.enabledValue)
        compare(mute.Accessible.name || mute.text, bridge.translate("Mute microphone"))
        compare(mute.Accessible.role, Accessible.CheckBox)
        verify(waitForPolish(mic))
        mouseClick(mute)
        compare(bridge.commands, [["first", "hdMicMute", "1"]])
        // The choice stays on screen until Wait catches up.
        bridge.replies[0]({value: "12"})
        publish({revision: 11})
        verify(mute.enabledValue && !bridge.micMuted)
        publish({revision: 12, hdMicMuted: true})
        compare(status.text, bridge.translate("Microphone muted"))
        // A press on the stem changes it without a command.
        publish({revision: 13, hdMicMuted: false})
        verify(!mute.enabledValue)
        compare(status.text, bridge.translate("Microphone in use"))
        mute.Accessible.toggleAction()
        compare(bridge.commands[1], ["first", "hdMicMute", "1"])
        verify(mute.Accessible.checked)
        bridge.replies[1](failure)
        verify(!mute.Accessible.checked)
        publish({revision: 14, hdMic: "ready", hdMicMuted: undefined})
        verify(!mute.visible)
    }

    // A press on the stem can change the mute while this switch is held.
    function test_held_mute_does_not_undo_the_stem_data() {
        return [{tag: "mouse"}, {tag: "keyboard"}]
    }
    function test_held_mute_does_not_undo_the_stem(data) {
        const mute = findChild(mic, "hdMicMute")
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 10, hdMic: "active", hdMicMuted: false}))
        verify(waitForPolish(mic))
        const keyboard = data.tag === "keyboard"
        if (keyboard) mute.forceActiveFocus(Qt.TabFocusReason)
        keyboard ? keyPress(Qt.Key_Space) : mousePress(mute)
        verify(mute.pressed)
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 11, hdMicMuted: true}))
        keyboard ? keyRelease(Qt.Key_Space) : mouseRelease(mute)
        compare(bridge.commands, [])
        verify(mute.enabledValue)
        mouseClick(mute)
        compare(bridge.commands, [["first", "hdMicMute", "0"]])
    }

    function test_forget_when_stereo_unavailable() {
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: null, rememberedHD: "stereo"}))
        const forget = findChild(mic, "forgetHD")
        verify(forget && forget.visible)
        verify(waitForPolish(mic))
        mouseClick(forget)
        compare(bridge.commands, [["first", "hdMic", "0"]])
    }

    function test_without_policy() {
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "unmanaged"}))
        verify(bridge.micEnabled)
        const status = findChild(mic, "micStatus")
        verify(status.visible && status.text.includes("PlasmaPods HD"))
        chooseHD()
        compare(bridge.commands, [["first", "hdMic", "0"]])
    }

    function test_stereo_loss_releases_consent_focus() {
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        remember.forceActiveFocus(Qt.TabFocusReason)
        verify(remember.activeFocus)
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: null}))
        verify(!remember.visible)
        keyClick(Qt.Key_Space)
        verify(!remember.enabledValue)
        verify(!remember.activeFocus)
        compare(bridge.commands, [])
    }

    function test_cancel() {
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        mouseClick(remember)
        verify(remember.enabledValue)
        const cancel = findChild(mic, "cancelHD")
        tryVerify(() => cancel.visible)
        mouseClick(cancel)
        verify(!cancel.visible)
        verify(!remember.enabledValue)
        compare(bridge.commands.length, 0)
    }

    function test_change_pair() {
        chooseHD()
        const choice = findChild(mic, "keepStereo")
        tryVerify(() => choice.visible)
        const remember = findChild(mic, "rememberHD")
        mouseClick(remember)
        verify(remember.enabledValue)
        bridge.publish(test, Object.assign({}, bridge.state, {current: "second"}))
        verify(!remember.enabledValue)
        verify(!choice.visible)
        compare(bridge.commands.length, 0)
    }
}
