import QtQuick
import QtQuick.Layouts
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
        bridge.publish(test, {revision: 1, status: "ready", current: "first", device: {model: {}}, hdMic: "off"})
    }

    function cleanup() {
        bridge.publish(test, {status: "offline"})
        tryCompare(findChild(mic, "micOptions"), "visible", false)
    }

    function chooseHD() {
        verify(waitForPolish(mic))
        const action = findChild(mic, "hdMic")
        verify(action.visible && action.enabled)
        mouseClick(action)
        verify(waitForPolish(mic))
    }

    function openSides() {
        const menu = findChild(mic, "micOptions")
        verify(waitForPolish(mic))
        mouseClick(findChild(mic, "micPicker"))
        tryCompare(menu, "opened", true)
        verify(waitForPolish(menu.contentItem))
        compare(menu.count, 3)
    }

    function test_hd_action_is_independent_of_side() {
        const model = {controls: ["microphone"], recording: true}
        bridge.publish(test, Object.assign({}, bridge.state, {language: 2, device: {model, settings: {microphone: 2}}}))
        const action = findChild(mic, "hdMic")
        verify(action.visible && action.enabled, "HD setup must be available with the side menu closed")
        compare(action.Accessible.role, Accessible.Button)
        verify(action.Accessible.name.includes("Microfono HD"))
        verify(action.Accessible.name.includes("Configura"))
        action.Accessible.pressAction()
        verify(findChild(mic, "enableHD").visible)
        compare(bridge.commands, [])
        action.Accessible.pressAction()
        verify(!mic.choosing)
        compare(bridge.commands, [])
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "active", hdMicKeepOn: true, hdMicMuted: false}))
        verify(waitForPolish(mic))
        const status = findChild(mic, "micStatus")
        const mute = findChild(mic, "hdMicMute")
        verify(status.visible && mute.visible && status.mapToItem(mic, 0, status.height).y <= mute.mapToItem(mic, 0, 0).y)
        verify(action.Accessible.description.includes(bridge.captureStatus))
        compare(findChild(mic, "micPicker").text, "Sinistro")
        action.Accessible.pressAction()
        compare(bridge.commands, [["first", "hdMic", "0"]])
    }

    function test_hd_action_leaves_room_for_large_text() {
        bridge.publish(test, Object.assign({}, bridge.state, {language: 2, hdMic: "failed", hdMicError: "noAudio"}))
        const action = findChild(mic, "hdMic")
        const status = findChild(mic, "micStatus")
        const oldActionSize = action.font.pixelSize
        const oldStatusSize = status.font.pixelSize
        try {
            action.font.pixelSize = status.font.pixelSize = 22
            verify(waitForPolish(mic))
            compare(status.lineCount, 1, "Do not split Sperimentale beside the retry button")
            verify(status.mapToItem(action, 0, status.height).y <= 0)
        } finally {
            action.font.pixelSize = oldActionSize
            status.font.pixelSize = oldStatusSize
        }
    }

    function test_wrapped_setup_action() {
        bridge.publish(test, Object.assign({}, bridge.state, {language: 2, hdMicDefault: false}))
        chooseHD()
        const advanced = findChild(mic, "advancedHD")
        const oldSize = advanced.font.pixelSize
        try {
            advanced.font.pixelSize = 26
            advanced.Accessible.pressAction()
            verify(waitForPolish(mic))
            verify(advanced.text.includes("\n"))
            verify(advanced.Layout.minimumHeight >= 2 * advanced.font.pixelSize, "Reserve space for both lines")
        } finally {
            advanced.font.pixelSize = oldSize
        }
    }

    function test_service_before_hd() {
        bridge.publish(test, {status: "ready", current: "first", device: {model: {controls: ["microphone"]}}})
        verify(findChild(mic, "micPicker").visible)
        verify(!findChild(mic, "hdMic").visible)
        verify(!findChild(mic, "micHint").visible)
    }

    function test_active_without_model() {
        bridge.publish(test, Object.assign({}, bridge.state, {device: {model: null}, hdMic: "active"}))
        const stop = findChild(mic, "hdMic")
        verify(stop.visible && stop.enabled)
        stop.Accessible.pressAction()
        compare(bridge.commands, [["first", "hdMic", "0"]])
    }

    function test_legacy_demo_action() {
        bridge.publish(test, Object.assign({}, bridge.state, {demo: true, hdMic: "failed", hdMicError: "noAudio"}))
        const action = findChild(mic, "hdMic")
        compare(action.title, bridge.translate("Enable HD"))
        action.Accessible.pressAction()
        compare(bridge.commands, [["first", "hdMic", "1"]])
    }

    function test_side_menu_opens_from_accessibility() {
        bridge.publish(test, Object.assign({}, bridge.state, {device: {model: {controls: ["microphone"]}}}))
        const picker = findChild(mic, "micPicker")
        compare(picker.Accessible.role, Accessible.ButtonMenu)
        picker.Accessible.pressAction()
        tryCompare(findChild(mic, "micOptions"), "opened", true)
        findChild(mic, "micSide2").Accessible.pressAction()
        tryCompare(findChild(mic, "micOptions"), "visible", false)
        compare(bridge.commands, [["first", "microphone", "2"]])
    }

    function test_hd_setup_from_accessibility() {
        verify(!findChild(mic, "micPicker").visible)
        findChild(mic, "hdMic").Accessible.pressAction()
        verify(!findChild(mic, "keepStereo") && !findChild(mic, "plainHD"))
        const enable = findChild(mic, "enableHD")
        verify(enable.visible && enable.enabled)
        compare(enable.Accessible.name, bridge.translate("Enable HD microphone"))
        compare(enable.Accessible.role, Accessible.Button)
        verify(enable.Accessible.description.includes("Bluetooth"))
        compare(bridge.commands, [])
        enable.Accessible.pressAction()
        compare(bridge.commands, [["first", "rememberHD", "2"]])
    }

    function test_startup_timeout_data() {
        return [{tag: "saved", language: 1, saved: "stereo", message: "waiting for audio"},
                {tag: "session", language: 2, saved: null, message: "in attesa dell’audio"}]
    }

    function test_startup_timeout(data) {
        const state = {revision: 2, status: "ready", current: "first", device: {model: {number: "A2031", controls: ["microphone"]}},
                       language: data.language, rememberedHD: data.saved, hdMic: "failed"}
        bridge.publish(test, state)
        const status = findChild(mic, "micHint")
        const generic = status.text
        verify(generic.includes("PipeWire"))
        verify(generic.includes(data.language === 1 ? "need FFmpeg" : "richiedere FFmpeg"), generic)
        bridge.publish(test, Object.assign({}, state, {hdMicKeepOn: false}))
        verify(!status.text.includes("FFmpeg"), status.text)
        bridge.publish(test, Object.assign({}, state, {hdMicError: "noAudio", hdMicStats: {startupTimeouts: 3}}))
        verify(status.visible && !bridge.micEnabled && !bridge.capturing)
        verify(status.text.includes(data.message) && status.text.includes("Bluetooth"), status.text)
        const retry = findChild(mic, "hdMic")
        verify(retry.visible && retry.enabled)
        compare(retry.title, bridge.translate("Retry HD…"))
        verify(waitForPolish(mic))
        mouseClick(retry)
        compare(retry.title, bridge.translate("Cancel"))
        verify(!status.visible)
        const remember = findChild(mic, "rememberHD")
        verify(remember.enabledValue)
        compare(bridge.commands, [])
        verify(waitForPolish(mic))
        if (!data.saved) mouseClick(remember)
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands, [["first", data.saved ? "rememberHD" : "sessionHD", "2"]])
        bridge.publish(test, Object.assign({}, state, {hdMic: "active"}))
        compare(retry.title, bridge.translate("Turn off HD"))
        verify(bridge.capturing)
        bridge.publish(test, state)
        compare(status.text, generic)
        compare(retry.title, bridge.translate("Set up…"))
    }

    function test_retry_closes_on_session_change() {
        const failed = Object.assign({}, bridge.state, {revision: 42, hdMic: "failed", hdMicError: "noAudio", rememberedHD: "stereo"})
        const retry = findChild(mic, "hdMic")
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
            verify(!mic.choosing)
            compare(retry.title, bridge.translate("Turn off HD"))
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

    function test_side_menu_clears_its_button_near_bottom() {
        const model = {controls: ["microphone"]}
        bridge.publish(test, Object.assign({}, bridge.state, {device: {model}}))
        const picker = findChild(mic, "micPicker")
        try {
            mic.y = height - picker.height - 8
            openSides()
            const menu = findChild(mic, "micOptions")
            verify(menu.contentItem.mapToItem(picker, 0, menu.contentItem.height).y < 0)
        } finally {
            mic.y = 0
        }
    }

    function test_default_side() {
        bridge.publish(test, {status: "ready", current: "first", language: 2, hdMic: "ready", revision: 1,
                              device: {model: {controls: ["microphone"]}, pendingEdits: {}}})
        compare(findChild(mic, "micPicker").text, "Automatico")
        compare(findChild(mic, "micLabel").text, "Lato microfono · predefinito")
        openSides()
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
        compare(label.text, "Lato microfono · salvato")
        const pendingEdits = {microphone: {value: 1, state: "sent"}}
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 2, device: {model, pendingEdits}}))
        compare(label.text, "Lato microfono · inviato")
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 3, device: {model, pendingEdits: {}, settings: {microphone: 2}}}))
        compare(picker.text, "Sinistro")
        compare(label.text, "Lato microfono")
        openSides()
        const left = findChild(mic, "micSide2")
        const right = findChild(mic, "micSide1")
        verify(left.checked && !right.checked)
        compare(right.text, "Destro · salvato")
        compare(left.text, "Sinistro")
        mouseClick(left)
        compare(bridge.commands, [["first", "microphone", "2"]])
    }

    function selectSide(index) {
        openSides()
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
        compare(findChild(mic, "micLabel").text, bridge.translate("Microphone side"))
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
        compare(label.text, bridge.translate("Microphone side"))
        selectSide(2)
        compare(bridge.commands.length, 2)
    }

    // Older services and links without stereo have no trial capability.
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
        verify(!findChild(mic, "hdMic").visible)
        if (!data.visible) return
        compare(findChild(mic, "micHint").visible, false)
        compare(findChild(mic, "forgetHD").visible, !!data.saved)
        compare(findChild(mic, "micPicker").visible, data.sides)
        if (!data.sides) return
        const menu = findChild(mic, "micOptions")
        verify(waitForPolish(mic))
        mouseClick(findChild(mic, "micPicker"))
        tryCompare(menu, "opened", true)
        compare(menu.count, 3)
        menu.close()
    }

    function trialState() {
        return {revision: 2, status: "ready", current: "first", device: {model: {recording: false}},
                hdMic: null, hdMicTrial: {aac: false, opus: false, dictation: false},
                hdMicKeepOn: true, hdMicDefault: true, hdMicDictation: true, hdMicOfferStandby: true}
    }

    function test_hd_trial_requires_explicit_choices() {
        const state = trialState()
        bridge.publish(test, state)
        const hint = findChild(mic, "micHint")
        verify(hint.visible && hint.text.includes(bridge.translate("HD compatibility is unknown for these AirPods.")))
        chooseHD()
        for (const id of ["rememberHD", "standbyHD", "hdMicKeepOn", "advancedHD"]) {
            verify(!findChild(mic, id).visible, id)
        }
        const dictation = findChild(mic, "trialDictation")
        verify(dictation.visible && !dictation.Accessible.checked)
        compare(dictation.Accessible.role, Accessible.CheckBox)
        dictation.Accessible.toggleAction()
        verify(dictation.Accessible.checked)
        compare(bridge.commands, [])
        const start = findChild(mic, "enableHD")
        start.Accessible.pressAction()
        compare(bridge.commands, [["first", "tryHD", "2"]])
        bridge.publish(test, Object.assign({}, state, {revision: 3, hdMic: "ready"}))
        bridge.replies[0]({value: "3"})
        verify(hint.text.includes("PlasmaPods HD"))
        bridge.publish(test, Object.assign({}, state, {revision: 4, hdMic: "failed", hdMicError: "noAudio"}))
        verify(hint.text.includes("Bluetooth"))
        chooseHD()
        verify(!dictation.Accessible.checked)
        start.Accessible.pressAction()
        compare(bridge.commands[1], ["first", "tryHD", "1"])
    }

    function test_hd_trial_pending_data() {
        return ["reply first", "snapshot first", "rejection", "restart", "switch", "stereo loss"].map(tag => ({tag}))
    }

    function test_hd_trial_pending(data) {
        const state = trialState()
        bridge.publish(test, state)
        chooseHD()
        const dictation = findChild(mic, "trialDictation")
        const start = findChild(mic, "enableHD")
        const action = findChild(mic, "hdMic")
        dictation.Accessible.toggleAction()
        start.Accessible.pressAction()
        verify(dictation.visible && dictation.Accessible.checked)
        verify(!dictation.enabled && !start.enabled && !action.enabled)
        compare(findChild(mic, "micStatus").text, bridge.translate("Preparing the microphone…"))
        action.Accessible.pressAction()
        start.Accessible.pressAction()
        compare(bridge.commands.length, 1)
        const reply = bridge.replies[0]
        const ready = Object.assign({}, state, {revision: 4, hdMic: "ready"})
        if (data.tag === "reply first") {
            reply({value: "4"})
            bridge.publish(test, Object.assign({}, state, {revision: 3}))
            verify(dictation.Accessible.checked && !start.enabled)
            bridge.publish(test, ready)
        } else if (data.tag === "snapshot first") {
            bridge.publish(test, ready)
            verify(action.enabled)
            reply({value: "4"})
        } else if (data.tag === "rejection") {
            reply(failure)
            verify(dictation.visible && dictation.Accessible.checked && start.enabled)
            dictation.Accessible.toggleAction()
            start.Accessible.pressAction()
            compare(bridge.commands[1], ["first", "tryHD", "1"])
            return
        } else {
            const change = data.tag === "restart" ? {revision: 1}
                : data.tag === "switch" ? {current: "other"} : {hdMicTrial: undefined}
            bridge.publish(test, Object.assign({}, state, change))
            reply({value: "4"})
            bridge.publish(test, state)
        }
        verify(!mic.choosing && action.enabled)
        verify(!dictation.Accessible.checked)
    }

    function test_hd_trial_retry_skips_intermediate_snapshots_data() {
        return [{tag: "reply first", replyFirst: true}, {tag: "snapshot first", replyFirst: false}]
    }

    function test_hd_trial_retry_skips_intermediate_snapshots(data) {
        const failed = Object.assign(trialState(), {hdMic: "failed", hdMicError: "noAudio"})
        bridge.publish(test, failed)
        chooseHD()
        const dictation = findChild(mic, "trialDictation")
        dictation.Accessible.toggleAction()
        findChild(mic, "enableHD").Accessible.pressAction()
        if (data.replyFirst) bridge.replies[0]({value: "3"})
        bridge.publish(test, Object.assign({}, failed, {revision: 4}))
        if (!data.replyFirst) bridge.replies[0]({value: "3"})
        verify(!mic.choosing && findChild(mic, "micHint").visible)
        chooseHD()
        verify(!dictation.Accessible.checked)
    }

    function test_hd_trial_decoded_audio() {
        const state = trialState()
        for (const [aac, opus] of [[false, false], [true, false], [false, true], [true, true]]) {
            bridge.publish(test, Object.assign({}, state, {hdMic: "active", hdMicTrial: {aac, opus, dictation: true}}))
            const result = findChild(mic, "trialResult")
            compare(result.visible, aac || opus)
            compare(result.text.includes("AAC"), aac)
            compare(result.text.includes("Opus"), opus)
        }
        findChild(mic, "hdMic").Accessible.pressAction()
        compare(bridge.commands, [["first", "tryHD", "0"]])
    }

    function test_hd_trial_chooser_ends_with_the_session() {
        const state = trialState()
        for (const change of [{revision: 1}, {current: "other"}, {hdMicTrial: undefined}]) {
            bridge.publish(test, state)
            chooseHD()
            const dictation = findChild(mic, "trialDictation")
            dictation.Accessible.toggleAction()
            bridge.publish(test, Object.assign({}, state, change))
            verify(!mic.choosing)
            verify(!dictation.Accessible.checked)
            compare(bridge.commands, [])
        }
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
        const choice = findChild(mic, "enableHD")
        tryVerify(() => choice.visible && choice.enabled)
        verify(waitForPolish(mic))
        mouseClick(choice)
        compare(bridge.commands, [["first", "rememberHD", "2"]])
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
        verify(findChild(mic, "micHint").visible)
        verify(waitForPolish(mic))
        const hd = findChild(mic, "hdMic")
        verify(!hd.enabled)
        hd.Accessible.pressAction()
        verify(!mic.choosing)
        compare(bridge.commands, [])
    }

    function test_consent_data() {
        return [{tag: "new", saved: null, mode: 2},
                {tag: "stereo", saved: "stereo", mode: 2},
                {tag: "plain", saved: "plain", mode: 1}]
    }

    function test_consent(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: data.saved}))
        chooseHD()
        compare(bridge.commands.length, 0)
        const choice = findChild(mic, "enableHD")
        verify(!!choice && choice.visible && choice.enabled)
        compare(choice.Accessible.description.includes("Bluetooth"), data.mode === 2)
        mouseClick(findChild(mic, "rememberHD"))
        mouseClick(choice)
        compare(bridge.commands, [["first", "sessionHD", String(data.mode)]])
        verify(!choice.visible)
    }

    function test_keep_available_data() {
        return test_consent_data()
    }

    function test_keep_available(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: data.saved}))
        chooseHD()
        // One explicit activation is enough for later connections too.
        const remember = findChild(mic, "rememberHD")
        verify(remember && remember.visible && remember.enabledValue)
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands, [["first", "rememberHD", String(data.mode)]])
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "active", rememberedHD: data.mode === 2 ? "stereo" : "plain"}))
        verify(bridge.capturing)
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "ready"}))
        verify(!bridge.capturing && bridge.micEnabled)
        compare(findChild(mic, "hdMic").title, bridge.translate("Turn off HD"))
        chooseHD()
        compare(bridge.commands[1], ["first", "hdMic", "0"])
    }

    function test_saved_choice_is_kept_when_enabling_again() {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "stereo"}))
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible)
        verify(remember.enabledValue)
        mouseClick(findChild(mic, "enableHD"))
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
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands, [["first", "sessionHD", "1"]])

        // Reopen before the service publishes the new preference.
        chooseHD()
        if (data.tag !== "pending") bridge.replies[0](data.tag === "accepted" ? {value: "2"} : failure)
        compare(remember.enabledValue, data.tag === "rejected")
        mouseClick(findChild(mic, "enableHD"))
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
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands[bridge.commands.length - 1], ["first", "sessionHD", "1"])
    }

    function test_forget_clears_remember_in_open_chooser() {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "plain"}))
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible)
        verify(remember.enabledValue)
        mouseClick(findChild(mic, "forgetHD"))
        compare(bridge.commands, [["first", "hdMic", "0"]])
        // Enabling before the daemon publishes the change must not save it again.
        verify(!remember.enabledValue)
        mouseClick(findChild(mic, "enableHD"))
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
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands[2], [pair, current ? "rememberHD" : "sessionHD", "1"])
    }

    function test_rejected_retry_keeps_accepted_opt_out_data() {
        return [{tag: "reply-first"}, {tag: "late-success"}, {tag: "legacy"}, {tag: "rejected-save"}, {tag: "save-before-reply"}]
    }

    function test_rejected_retry_keeps_accepted_opt_out(data) {
        const legacy = data.tag === "legacy"
        bridge.publish(test, Object.assign({}, bridge.state, {revision: legacy ? undefined : 10, rememberedHD: "plain"}))
        mouseClick(findChild(mic, "forgetHD"))
        const late = data.tag === "late-success" || data.tag === "save-before-reply"
        if (!late) bridge.replies[0]({value: legacy ? "ok" : "12"})
        if (!legacy) bridge.publish(test, Object.assign({}, bridge.state, {revision: 11}))
        chooseHD()
        const save = data.tag === "rejected-save" || data.tag === "save-before-reply"
        if (save) mouseClick(findChild(mic, "rememberHD"))
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands[1], ["first", save ? "rememberHD" : "sessionHD", "1"])
        bridge.replies[1](failure)
        if (data.tag === "late-success") bridge.replies[0]({value: "12"})
        chooseHD()
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands[2], ["first", "sessionHD", "1"])
    }

    function test_other_widget_stops_after_our_forget_data() {
        return [{tag: "reply first"}, {tag: "reply last"}]
    }

    function test_other_widget_stops_after_our_forget(data) {
        const publish = (revision, rememberedHD, hdMic = "off") =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD, hdMic}))
        const reply = () => bridge.replies[0]({value: "11"})
        publish(10, "plain")
        mic.forget("hdMic", 0)
        publish(11, null)
        if (data.tag === "reply first") reply()
        // The newer save ends the opt-out even if HD has already stopped.
        publish(12, "stereo", "opening")
        publish(13, null)
        if (data.tag === "reply last") reply()
        mic.choosing = true
        mic.start()
        compare(bridge.commands[1], ["first", "rememberHD", "2"])
    }

    function test_other_widget_save_before_our_forget_data() {
        return [{tag: "reply first"}, {tag: "reply between"}, {tag: "reply last"}]
    }

    function test_other_widget_save_before_our_forget(data) {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        const reply = () => bridge.replies[0]({value: "13"})
        publish(10, "plain")
        mic.forget("hdMic", 0)
        if (data.tag === "reply first") reply()
        // Another widget clears and re-saves HD before our opt-out takes effect.
        publish(11, null)
        publish(12, "stereo")
        if (data.tag === "reply between") reply()
        publish(13, null)
        if (data.tag === "reply last") reply()
        mic.choosing = true
        mic.start()
        compare(bridge.commands[1], ["first", "sessionHD", "2"])
    }

    function test_latest_forget_survives_an_earlier_clear_data() {
        return [
            {tag: "reply first", before: [0, 1, 2], after: []},
            {tag: "state first", before: [], after: [0, 1, 2]},
            {tag: "two saves", before: [0], after: [1, 2, 3]},
            {tag: "reversed", before: [2, 0], after: [1, 3]}
        ]
    }

    function test_latest_forget_survives_an_earlier_clear(data) {
        const publish = (revision, rememberedHD, hdMic = "off") =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD, hdMic}))
        const save = () => {
            mic.choosing = true
            findChild(mic, "rememberHD").change(true)
            mic.start()
        }
        const offset = data.before.length + data.after.length - 3
        publish(10, "plain")
        if (offset) save()
        mic.forget("hdMic", 0)
        save()
        mic.forget("hdMic", 0)
        const reply = i => bridge.replies[i]({value: String(11 + i)})
        if (offset) publish(11, "plain", "opening")
        data.before.forEach(reply)
        publish(11 + offset, null)
        publish(12 + offset, "plain", "opening")
        publish(13 + offset, null)
        data.after.forEach(reply)
        mic.choosing = true
        mic.start()
        compare(bridge.commands[3 + offset], ["first", "sessionHD", "2"])
    }

    // The failed opt-out was published while the earlier save still awaited its reply.
    function test_late_save_releases_a_newer_opt_out_for_the_next_choice() {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        publish(10, "plain")
        mic.choosing = true
        mic.start()
        mic.forget("hdMic", 0)
        publish(11, "plain")
        bridge.replies[1]({isError: true, error: {message: "Could not save settings"}})
        publish(12, null)
        bridge.replies[0]({value: "11"})
        const remember = findChild(mic, "rememberHD")
        verify(!remember.enabledValue)
        // Another widget saves HD and then stops it.
        publish(13, "stereo")
        verify(remember.enabledValue)
        publish(14, null)
        verify(remember.enabledValue)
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

    // Another widget can save a mode. Turning HD off later is not an opt-out.
    function test_save_from_elsewhere_ends_the_opt_out() {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        publish(10, "plain")
        mic.forget("hdMic", 0)
        bridge.replies[0]({value: "11"})
        const remember = findChild(mic, "rememberHD")
        publish(12, "stereo")
        publish(13, null)
        verify(remember.enabledValue)
    }

    function test_late_save_does_not_undo_the_opt_out() {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        publish(10, null)
        const remember = findChild(mic, "rememberHD")
        mic.choosing = true
        mic.start()
        bridge.replies[0]({value: "12"})
        mic.choosing = true
        remember.change(false)
        mic.start()
        compare(bridge.commands, [["first", "rememberHD", "2"], ["first", "sessionHD", "2"]])
        // The first save can arrive before or after the reply to the opt-out.
        publish(12, "stereo")
        verify(!remember.enabledValue)
        bridge.replies[1]({value: "14"})
        publish(13, "stereo")
        verify(!remember.enabledValue)
        publish(14, null)
        verify(!remember.enabledValue)
    }

    function test_save_reply_after_a_newer_change_data() {
        return [{tag: "forget", saved: "11"}, {tag: "pair", saved: "13"}]
    }

    // Wait and SetFor are independent, so a save can be confirmed late.
    function test_save_reply_after_a_newer_change(data) {
        const publish = (revision, rememberedHD, current = "first") =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD, current}))
        publish(10, null)
        mic.choosing = true
        mic.start()
        const pair = data.tag === "pair" ? "second" : "first"
        publish(10, null, pair)
        mic.forget("hdMic", 0)
        bridge.replies[1]({value: "12"})
        bridge.replies[0]({value: data.saved})
        publish(11, "stereo", pair)
        verify(!findChild(mic, "rememberHD").enabledValue)
        publish(12, null, pair)
        verify(!findChild(mic, "rememberHD").enabledValue)
    }

    function test_save_published_before_the_forget_reply() {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        publish(10, "plain")
        mic.forget("hdMic", 0)
        publish(12, "stereo")
        bridge.replies[0]({value: "11"})
        publish(13, null)
        verify(findChild(mic, "rememberHD").enabledValue)
    }

    function test_unsaved_forget_across_widgets_data() {
        return [{tag: "wait first"}, {tag: "snapshot first"}, {tag: "stale save"}]
    }

    function test_unsaved_forget_across_widgets(data) {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        const stale = data.tag === "stale save"
        publish(10, stale ? null : "plain")
        if (stale) {
            mic.choosing = true
            mic.start()
            bridge.replies[0]({value: "11"})
            mic.choosing = true
            findChild(mic, "rememberHD").change(false)
            mic.start()
        } else {
            mic.forget("hdMic", 0)
        }
        bridge.replies[Number(stale)]({isError: true, error: {message: "Could not save settings"}})
        // The extra read cannot predate the failure. The long poll can.
        const snapshot = () => bridge.snapshotReply({value: JSON.stringify(
            Object.assign({}, bridge.state, {revision: stale ? 13 : 12, rememberedHD: stale ? null : "stereo"})
        )})
        if (data.tag === "snapshot first") snapshot()
        publish(12, "stereo")
        if (data.tag !== "snapshot first") snapshot()
        if (stale) publish(13, null)
        mic.choosing = true
        mic.start()
        compare(bridge.commands[bridge.commands.length - 1], ["first", stale ? "sessionHD" : "rememberHD", "2"])
    }

    function test_failed_hd_save_while_wait_is_behind_data() {
        return [{tag: "reply"}, {tag: "old state"}, {tag: "cleared"}, {tag: "legacy"}, {tag: "save again"}]
    }

    function test_failed_hd_save_while_wait_is_behind(data) {
        const publish = (revision, rememberedHD) => bridge.publish(test, Object.assign({}, bridge.state, {
            revision: data.tag === "legacy" ? undefined : revision, rememberedHD
        }))
        publish(10, "plain")
        mic.forget("hdMic", 0)
        bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        if (data.tag !== "reply") publish(11, "plain")
        const cleared = data.tag === "cleared"
        if (cleared) publish(12, null)
        mic.choosing = true
        const remember = findChild(mic, "rememberHD")
        if (data.tag === "save again") {
            remember.change(true)
            mic.start()
            bridge.replies[1]({value: "13"})
            verify(remember.enabledValue)
            return
        }
        mic.start()
        compare(bridge.commands[1], ["first", "sessionHD", cleared ? "2" : "1"])
    }

    function test_retry_while_checking_unsaved_opt_out_data() {
        return [
            {tag: "rejected"},
            {tag: "rejected before write error", lateError: true},
            {tag: "rejected after save", lateRetry: true},
            {tag: "snapshot after stop", lateRead: true},
            {tag: "accepted", accepted: true},
            {tag: "accepted after save", accepted: true, lateRetry: true}
        ]
    }

    // A session-only start can race the fresh read after an unsaved opt-out.
    function test_retry_while_checking_unsaved_opt_out(data) {
        const publish = (revision, rememberedHD, hdMic = "off") =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD, hdMic}))
        publish(10, "plain")
        bridge.snapshotReply = null
        mic.forget("hdMic", 0)
        const unsaved = () => bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        const retry = () => bridge.replies[1](data.accepted ? {value: "14"} : failure)
        const snapshot = () => bridge.snapshotReply({value: JSON.stringify(
            Object.assign({}, bridge.state, {revision: 12, rememberedHD: null})
        )})
        if (!data.lateError) unsaved()
        mic.choosing = true
        mic.start()
        compare(bridge.commands[1], ["first", "sessionHD", "1"])
        if (!data.lateRetry && !data.accepted) retry()
        if (data.lateError) unsaved()
        verify(!!bridge.snapshotReply)
        publish(11, "plain")
        verify(!findChild(mic, "rememberHD").enabledValue)
        // Wait skips the opt-out. Another widget saves HD before the next clear.
        publish(13, "stereo", data.accepted ? "failed" : "opening")
        if (data.accepted && !data.lateRetry) retry()
        if (!data.lateRead) snapshot()
        publish(14, null, data.accepted ? "opening" : "off")
        if (data.lateRead) snapshot()
        if (data.lateRetry) retry()
        if (data.accepted) publish(15, null)
        mic.choosing = true
        mic.start()
        compare(bridge.commands[2], ["first", data.accepted ? "sessionHD" : "rememberHD", "2"])
    }

    function test_rejected_retry_after_published_clear() {
        const publish = (revision, rememberedHD, hdMic = "off") =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD, hdMic}))
        publish(10, "plain")
        mic.forget("hdMic", 0)
        bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        bridge.snapshotReply({value: JSON.stringify(Object.assign({}, bridge.state, {revision: 11, rememberedHD: null}))})
        publish(11, null)
        mic.choosing = true
        mic.start()
        compare(bridge.commands[1], ["first", "sessionHD", "2"])
        // Another widget has already started HD, so the retry is rejected.
        publish(12, "stereo", "opening")
        bridge.replies[1](failure)
        publish(13, null)
        mic.choosing = true
        mic.start()
        compare(bridge.commands[2], ["first", "rememberHD", "2"])
    }

    function test_prior_save_cannot_override_a_new_forget_data() {
        return [
            {tag: "clear", clear: true},
            {tag: "skipped clear"},
            {tag: "late reply", late: true},
            {tag: "late snapshot", clear: true, snapshot: true},
            {tag: "retry before reply", retry: true},
            {tag: "retry before snapshot", retry: true, snapshot: true}
        ]
    }

    function test_prior_save_cannot_override_a_new_forget(data) {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        publish(10, "plain")
        mic.forget("hdMic", 0)
        const reply = () => bridge.replies[0]({value: "11"})
        if (data.snapshot) bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        else if (!data.late && !data.retry) reply()
        if (data.clear) publish(11, null)
        publish(12, "stereo")
        if (data.late) reply()
        if (!data.retry) verify(findChild(mic, "rememberHD").enabledValue)
        mic.forget("hdMic", 0)
        if (data.retry && !data.snapshot) reply()
        bridge.replies[1](failure)
        if (data.snapshot)
            bridge.snapshotReply({value: JSON.stringify(Object.assign({}, bridge.state, {revision: 11, rememberedHD: null}))})
        publish(13, null)
        mic.choosing = true
        mic.start()
        compare(bridge.commands[2], ["first", "sessionHD", "2"])
    }

    function test_save_reply_after_another_widget_stops_hd() {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        publish(10, "plain")
        mic.forget("hdMic", 0)
        bridge.replies[0]({value: "11"})
        publish(11, null)
        mic.choosing = true
        findChild(mic, "rememberHD").change(true)
        mic.start()
        compare(bridge.commands[1], ["first", "rememberHD", "2"])
        publish(13, null)
        bridge.replies[1]({value: "12"})
        mic.choosing = true
        mic.start()
        compare(bridge.commands[2], ["first", "rememberHD", "2"])
    }

    function test_retry_after_unsaved_hd_opt_out_data() {
        return [{tag: "failure first"}, {tag: "failure last"}]
    }

    function test_retry_after_unsaved_hd_opt_out(data) {
        const publish = (revision, rememberedHD) =>
            bridge.publish(test, Object.assign({}, bridge.state, {revision, rememberedHD}))
        publish(10, "plain")
        mic.forget("hdMic", 0)
        mic.forget("hdMic", 0)
        const failed = () => bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        if (data.tag === "failure first") failed()
        bridge.replies[1]({value: "13"})
        if (data.tag === "failure last") failed()
        const remember = findChild(mic, "rememberHD")
        publish(11, "plain")
        verify(!remember.enabledValue)
        publish(14, "stereo")
        verify(remember.enabledValue)
    }

    // An opt-out holds on this connection even if the service cannot save it.
    function test_unsaved_opt_out_keeps_the_default_off() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 10, rememberedHD: "plain"}))
        mic.forget("hdMic", 0)
        bridge.replies[0](failure)
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 11, rememberedHD: null}))
        verify(!findChild(mic, "rememberHD").enabledValue)
    }

    // Older services reply without a revision, and Wait can skip the cleared choice.
    function test_legacy_save_survives_a_rejected_forget() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: undefined, rememberedHD: "plain"}))
        const remember = findChild(mic, "rememberHD")
        mic.forget("hdMic", 0)
        bridge.replies[0]({value: "ok"})
        mic.choosing = true
        remember.change(true)
        mic.start()
        mic.forget("hdMic", 0)
        bridge.replies[2](failure)
        bridge.replies[1]({value: "ok"})
        verify(remember.enabledValue)
    }

    // Without a revision, only the order of the requests tells which one is newer.
    function test_legacy_save_does_not_undo_a_newer_forget() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: undefined, rememberedHD: "plain"}))
        const remember = findChild(mic, "rememberHD")
        mic.choosing = true
        mic.start()
        mic.forget("hdMic", 0)
        bridge.replies[1]({value: "ok"})
        bridge.replies[0]({value: "ok"})
        verify(!remember.enabledValue)
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: null}))
        verify(!remember.enabledValue)
    }

    // Replies can arrive in any order. The last choice saved the mode again.
    function test_legacy_save_outlives_older_replies() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: undefined, rememberedHD: "plain"}))
        const remember = findChild(mic, "rememberHD")
        mic.choosing = true
        mic.start()
        mic.forget("hdMic", 0)
        mic.choosing = true
        remember.change(true)
        mic.start()
        compare(bridge.commands.map(command => command[1]), ["rememberHD", "hdMic", "rememberHD"])
        for (const index of [2, 0, 1]) bridge.replies[index]({value: "ok"})
        verify(remember.enabledValue)
    }

    // Beta 4 has hdMic but no rememberedHD field or reusable input.
    function test_one_call_service() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: undefined}))
        chooseHD()
        const enable = findChild(mic, "enableHD")
        verify(enable.visible && enable.enabled)
        verify(!findChild(mic, "rememberHD").visible)
        verify(enable.Accessible.description.includes(bridge.translate(
            "Apps can record from HD for one call. Enable it again for the next call.")))
        compare(bridge.commands, [])
        enable.Accessible.pressAction()
        compare(bridge.commands, [["first", "hdMic", "1"]])
        bridge.replies[0]({value: "ok"})
        bridge.publish(test, Object.assign({}, bridge.state, {hdMic: "active"}))
        chooseHD()
        compare(bridge.commands[1], ["first", "hdMic", "0"])
    }

    // Beta 5 has no revision and lacks the WirePlumber version check.
    function test_legacy_service_asks_before_remembering() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: undefined, rememberedHD: null}))
        const remember = findChild(mic, "rememberHD")
        mic.choosing = true
        verify(remember.visible && !remember.enabledValue)
        const enable = findChild(mic, "enableHD")
        verify(!!enable && enable.visible && !enable.Accessible.description.includes("Bluetooth"))
        enable.Accessible.pressAction()
        compare(bridge.commands, [["first", "sessionHD", "1"]])
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 10}))
        mic.choosing = true
        mic.optedOut = false
        verify(remember.enabledValue)
    }

    function test_forget_holds_when_chooser_opens_before_update_data() {
        return [{tag: "legacy", revision: 0}, {tag: "current", revision: 1}]
    }

    function test_forget_holds_when_chooser_opens_before_update(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: data.revision, rememberedHD: "plain"}))
        wait(Qt.styleHints.mouseDoubleClickInterval)
        mouseClick(findChild(mic, "forgetHD"))
        compare(bridge.commands, [["first", "hdMic", "0"]])
        // The chooser opens before the daemon publishes the forgotten choice.
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        tryVerify(() => remember.visible)
        verify(!remember.enabledValue)
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands[1], ["first", "sessionHD", "1"])
        // Still before the update: a session choice must not bring it back.
        wait(Qt.styleHints.mouseDoubleClickInterval)
        chooseHD()
        tryVerify(() => remember.visible)
        verify(!remember.enabledValue)
        // Once published, a choice saved later shows again.
        if (data.revision) bridge.replies[1]({value: "3"})
        bridge.publish(test, Object.assign({}, bridge.state, {revision: data.revision ? 3 : 0, rememberedHD: null}))
        bridge.publish(test, Object.assign({}, bridge.state, {revision: data.revision ? 4 : 0, rememberedHD: "stereo"}))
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
        verify(!remember.visible)
        wait(Qt.styleHints.mouseDoubleClickInterval)
        chooseHD()
        tryVerify(() => remember.visible)
        verify(remember.enabledValue)
        mouseClick(remember)
        mouseClick(findChild(mic, "enableHD"))
        compare(bridge.commands, [["second", "sessionHD", "2"]])
    }

    function test_first_standby_choice_data() {
        return [{tag: "recommended", keep: true, remember: true},
                {tag: "no standby", keep: false, remember: true},
                {tag: "this connection", keep: true, remember: false}]
    }

    function test_first_standby_choice(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 2, rememberedHD: null,
            hdMicOfferStandby: true, hdMicKeepOn: false, hdMicDefault: false, hdMicDictation: false}))
        chooseHD()
        const standby = findChild(mic, "standbyHD")
        verify(!!standby && standby.visible && standby.Accessible.checked)
        const enable = findChild(mic, "enableHD")
        verify(enable.Accessible.description.includes("60"))
        standby.Accessible.toggleAction()
        verify(!standby.Accessible.checked)
        findChild(mic, "hdMic").Accessible.pressAction()
        verify(!mic.choosing)
        chooseHD()
        verify(standby.Accessible.checked)
        if (!data.keep) standby.Accessible.toggleAction()
        if (!data.remember) findChild(mic, "rememberHD").Accessible.toggleAction()
        compare(enable.Accessible.description.includes("60"), data.keep)
        compare(bridge.commands, [])
        enable.Accessible.pressAction()
        compare(bridge.commands, [["first", data.remember ? "rememberHD" : "sessionHD", data.keep ? "4" : "3"]])
    }

    function test_reopen_during_first_setup_data() {
        return [{tag: "remember", remember: true}, {tag: "session only", remember: false}]
    }

    function test_reopen_during_first_setup(data) {
        const publish = changes => bridge.publish(test, Object.assign({}, bridge.state, changes))
        publish({revision: 2, rememberedHD: null, hdMicKeepOn: false, hdMicOfferStandby: true})
        chooseHD()
        const standby = findChild(mic, "standbyHD")
        const enable = findChild(mic, "enableHD")
        standby.Accessible.toggleAction()
        if (!data.remember) findChild(mic, "rememberHD").Accessible.toggleAction()
        enable.Accessible.pressAction()
        chooseHD()
        verify(!standby.checked && !enable.enabled)
        bridge.replies[0]({value: "4"})
        publish({revision: 3})
        findChild(mic, "hdMic").Accessible.pressAction()
        chooseHD()
        verify(!standby.checked && !enable.enabled)
        enable.Accessible.pressAction()
        compare(bridge.commands.length, 1)
        publish({revision: 4, hdMicOfferStandby: false, rememberedHD: data.remember ? "stereo" : null})
        verify(!standby.visible && enable.enabled)
    }

    function test_saved_standby_can_be_revoked_during_setup() {
        const publish = changes => bridge.publish(test, Object.assign({}, bridge.state, changes))
        publish({revision: 2, hdMicKeepOn: true, hdMicOfferStandby: false})
        chooseHD()
        const enable = findChild(mic, "enableHD")
        const keep = findChild(mic, "hdMicKeepOn")
        verify(!findChild(mic, "standbyHD").visible)
        verify(keep.visible && keep.Accessible.checked)
        verify(enable.Accessible.description.includes("60"))
        keep.Accessible.toggleAction()
        verify(!enable.enabled)
        enable.Accessible.pressAction()
        compare(bridge.commands, [["first", "hdMicKeepOn", "0"]])
        bridge.replies[0]({value: "3"})
        publish({revision: 3, hdMicKeepOn: false})
        verify(enable.enabled && !enable.Accessible.description.includes("60"))
        enable.Accessible.pressAction()
        compare(bridge.commands[1], ["first", "rememberHD", "2"])
    }

    function showAdvanced() {
        const advanced = findChild(mic, "advancedHD")
        verify(!!advanced && advanced.visible)
        compare(advanced.Accessible.name, bridge.translate("Advanced options"))
        advanced.Accessible.pressAction()
        compare(advanced.Accessible.name, bridge.translate("Hide advanced options"))
        verify(waitForPolish(mic))
    }

    function test_advanced_options_are_optional() {
        const snapshot = {revision: 3, hdMicKeepOn: false, hdMicDefault: false, hdMicDictation: false}
        bridge.publish(test, Object.assign({}, bridge.state, snapshot))
        chooseHD()
        const input = findChild(mic, "hdMicDefault")
        const dictation = findChild(mic, "hdMicDictation")
        verify(!input.visible && !dictation.visible)
        showAdvanced()
        verify(input.visible && dictation.visible)
        verify(!input.checked && !dictation.checked)
        const advanced = findChild(mic, "advancedHD")
        advanced.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        verify(!input.visible && !dictation.visible)
        showAdvanced()
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 1}))
        verify(!mic.choosing)
        chooseHD()
        verify(!input.visible && !dictation.visible)
        compare(bridge.commands, [])
    }

    function test_advanced_choice_data() {
        return [
            {tag: "dictation", key: "hdMicDictation", label: "Try dictation for Superwhisper"},
            {tag: "default input", key: "hdMicDefault", label: "Make HD the default input when enabled"}
        ]
    }

    function test_advanced_choice(data) {
        const key = data.key
        const option = findChild(mic, key)
        verify(!!option)
        const publish = changes => bridge.publish(test, Object.assign({}, bridge.state, changes))
        chooseHD()
        verify(!option.visible) // Older service
        publish({revision: 10, [key]: false})
        showAdvanced()
        verify(option.visible && !option.Accessible.checked)
        compare(option.Accessible.name || option.text, bridge.translate(data.label))
        compare(option.Accessible.role, Accessible.CheckBox)
        option.Accessible.toggleAction()
        compare(bridge.commands, [["first", key, "1"]])
        verify(!findChild(mic, "enableHD").enabled)
        bridge.replies[0]({value:"12"})
        publish({revision: 11})
        verify(option.Accessible.checked)
        publish({revision: 12, [key]: true})
        verify(findChild(mic, "enableHD").enabled)
        option.Accessible.toggleAction()
        compare(bridge.commands[1], ["first", key, "0"])
        publish({revision: 1})
        bridge.replies[1]({value:"13"})
        verify(!mic.choosing)
        chooseHD()
        if (key === "hdMicDictation") showAdvanced()
        verify(option.visible && option.Accessible.checked)
        publish({revision: 2, current: "second", [key]: false})
        chooseHD()
        showAdvanced()
        verify(!option.Accessible.checked)
        publish({revision: 3, current: "first", [key]: true})
        chooseHD()
        if (key === "hdMicDictation") showAdvanced()
        verify(option.visible && option.Accessible.checked)
    }

    function test_default_warning_ends_with_the_input() {
        const option = findChild(mic, "hdMicDefault")
        const publish = changes => bridge.publish(test, Object.assign({}, bridge.state, changes))
        publish({revision: 3, current: "first", hdMicDefault: true, hdMic: "ready", hdMicDefaultFailed: true})
        verify(!option.visible && findChild(mic, "hdDefaultWarning").visible)
        publish({revision: 4, hdMic: "failed", hdMicDefaultFailed: undefined})
        verify(!findChild(mic, "hdDefaultWarning").visible)
        compare(findChild(mic, "micHint").text, bridge.translate("HD unavailable. Check PipeWire."))
        publish({revision: 5, hdMic: "off"})
        chooseHD()
        verify(!findChild(mic, "advancedHD").visible)
        verify(option.visible && option.Accessible.checked)
    }

    function test_between_recordings() {
        const keep = findChild(mic, "hdMicKeepOn")
        verify(!!keep)
        const publish = changes => bridge.publish(test, Object.assign({}, bridge.state, changes))
        publish({hdMicKeepOn: false})
        verify(!keep.visible) // The normal tab order stays unchanged with HD off.
        publish({hdMicKeepOn: true})
        verify(keep.visible) // A saved opt-in can be revoked before the next call.
        publish({hdMicKeepOn: undefined})
        publish({revision: 10, hdMic: "ready"})
        verify(!keep.visible) // Older service
        publish({hdMicKeepOn: false})
        verify(keep.visible && !keep.Accessible.checked)
        compare(keep.Accessible.role, Accessible.CheckBox)
        compare(keep.Accessible.name || keep.text, bridge.translate("Keep HD on between recordings"))
        verify(keep.Accessible.description.includes("60"))
        keep.Accessible.toggleAction()
        compare(bridge.commands, [["first", "hdMicKeepOn", "1"]])
        bridge.replies[0]({value:"12"})
        publish({revision: 11})
        verify(keep.Accessible.checked)
        publish({revision: 12, hdMicKeepOn: true, hdMic: "active", hdMicStandby: true})
        verify(bridge.capturing && !bridge.micMuted)
        compare(bridge.captureStatus, bridge.translate("Microphone still on between recordings"))
        compare(findChild(mic, "micStatus").text, bridge.captureStatus)
        verify(!findChild(mic, "hdMicMute").visible)
        keep.Accessible.toggleAction()
        compare(bridge.commands[1], ["first", "hdMicKeepOn", "0"])
        publish({revision: 1, hdMic: "ready", hdMicStandby: undefined})
        bridge.replies[1]({value:"13"})
        verify(keep.Accessible.checked)
        publish({revision: 2, current: "second", hdMicKeepOn: false})
        verify(!keep.Accessible.checked)
        publish({revision: 3, current: "first", hdMicKeepOn: true})
        verify(keep.Accessible.checked)
        publish({revision: 4, hdMic: null})
        verify(!keep.visible)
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

    function test_opt_out_lasts_for_the_connection_data() {
        return [{tag: "forget", saved: "plain"}, {tag: "session", saved: null}]
    }

    // A late reply can change the switch between press and release.
    function test_press_keeps_its_remember_choice_data() {
        return [{tag: "stereo"}, {tag: "plain"}]
    }

    function test_press_keeps_its_remember_choice(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: data.tag}))
        mic.forget("hdMic", 0)
        mic.choosing = true
        const remember = findChild(mic, "rememberHD")
        const button = findChild(mic, "enableHD")
        verify(!remember.enabledValue)
        verify(waitForPolish(mic))
        mousePress(button)
        verify(button.pressed)
        bridge.replies[0](failure)
        verify(remember.enabledValue)
        mouseRelease(button)
        compare(bridge.commands, [["first", "hdMic", "0"]])
        verify(button.enabled)
    }

    function test_held_enable_cannot_grant_new_stereo_permission() {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "plain"}))
        chooseHD()
        const button = findChild(mic, "enableHD")
        verify(!!button && button.visible)
        mousePress(button)
        verify(button.pressed)
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 2, rememberedHD: null}))
        mouseRelease(button)
        compare(bridge.commands, [])
        verify(button.enabled && button.Accessible.description.includes("Bluetooth"))
        mouseClick(button)
        compare(bridge.commands, [["first", "rememberHD", "2"]])
    }

    // A default must not undo an opt-out the user just made.
    function test_opt_out_lasts_for_the_connection(data) {
        const ready = Object.assign({}, bridge.state, {rememberedHD: data.saved})
        bridge.publish(test, ready)
        const remember = findChild(mic, "rememberHD")
        if (data.saved) {
            findChild(mic, "forgetHD").clicked()
        } else {
            mic.choosing = true
            verify(remember.enabledValue)
            remember.change(false)
            mic.start()
        }
        bridge.replies[0]({value: "ok"})
        bridge.publish(test, Object.assign({}, ready, {rememberedHD: null, hdMic: "active"}))
        bridge.publish(test, Object.assign({}, ready, {rememberedHD: null, hdMic: "off"}))
        mic.choosing = true
        verify(!remember.enabledValue, "the opt-out was undone")
        // Remembering again on purpose ends the opt-out, once it is saved.
        for (const reply of [failure, {value: "ok"}]) {
            mic.choosing = true
            verify(!remember.enabledValue, "a failed save undid the opt-out")
            remember.change(true)
            mic.start()
            compare(bridge.commands[bridge.commands.length - 1], ["first", "rememberHD", "2"])
            bridge.replies[bridge.replies.length - 1](reply)
        }
        bridge.publish(test, Object.assign({}, ready, {rememberedHD: "stereo", hdMic: "active"}))
        bridge.publish(test, Object.assign({}, ready, {rememberedHD: null, hdMic: "off"}))
        mic.choosing = true
        verify(remember.enabledValue)
        // So does a new connection.
        mic.forget("hdMic", 0)
        verify(!remember.enabledValue)
        bridge.publish(test, {status: "offline"})
        bridge.publish(test, Object.assign({}, ready, {rememberedHD: null}))
        verify(remember.enabledValue)
    }

    function test_automatic_hd_before_and_after_a_reader() {
        const publish = changes => bridge.publish(test, Object.assign({}, bridge.state, changes))
        const hint = findChild(mic, "micHint")
        const button = findChild(mic, "hdMic")
        publish({revision: 2, rememberedHD: "plain", hdMicDefault: true, hdMicKeepOn: true})
        compare(hint.text, bridge.translate("Automatic HD is enabled for these AirPods."))
        verify(findChild(mic, "forgetHD").visible && !bridge.capturing)
        publish({revision: 3, hdMic: "ready"})
        const routing = bridge.translate("Apps using the system default may record from HD. Turn off HD to change this setting.")
        compare(hint.text, routing)
        verify(button.Accessible.description.includes(routing))
        verify(bridge.micEnabled && !bridge.capturing)
        publish({revision: 4, hdMic: "active"})
        verify(bridge.capturing && !hint.visible)
        publish({revision: 5, hdMic: "ready", hdMicDefaultFailed: true})
        verify(findChild(mic, "hdDefaultWarning").visible)
        compare(hint.text, bridge.translate("Select PlasmaPods HD as the input in your app."))
        publish({revision: 6, hdMic: "unmanaged"})
        verify(hint.text.includes("PlasmaPods HD"))
        verify(findChild(mic, "hdDefaultWarning").visible)
        publish({revision: 7, hdMicDefaultFailed: undefined})
        verify(hint.text.includes(routing))
        verify(hint.text.includes(bridge.translate("The system manages automatic switching to hands-free mode.")))
        publish({revision: 8, hdMic: "ready"})
        compare(hint.text, routing)
        button.Accessible.pressAction()
        compare(bridge.commands, [["first", "hdMic", "0"]])
        publish({revision: 1, current: "second", rememberedHD: null, hdMic: "off", hdMicDefault: false})
        verify(!hint.visible && !bridge.micEnabled)
    }

    function test_default_input_disclosed_before_reenabling() {
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 2, hdMicDefault: true}))
        chooseHD()
        const enable = findChild(mic, "enableHD")
        const input = findChild(mic, "hdMicDefault")
        verify(enable.Accessible.description.includes(input.explanation))
        verify(input.visible && input.checked)
        input.Accessible.toggleAction()
        compare(bridge.commands, [["first", "hdMicDefault", "0"]])
        verify(!enable.enabled)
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
        compare(findChild(mic, "micStatus").text, bridge.translate("Input ready"))
        const status = findChild(mic, "micHint")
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
        verify(remember.enabledValue)
        verify(!remember.activeFocus)
        compare(bridge.commands, [])
    }

    function test_cancel() {
        chooseHD()
        const remember = findChild(mic, "rememberHD")
        mouseClick(remember)
        verify(!remember.enabledValue)
        const cancel = findChild(mic, "hdMic")
        compare(cancel.title, bridge.translate("Cancel"))
        mouseClick(cancel)
        compare(cancel.title, bridge.translate("Set up…"))
        verify(remember.enabledValue)
        compare(bridge.commands.length, 0)
    }

    function test_change_pair() {
        chooseHD()
        const choice = findChild(mic, "enableHD")
        tryVerify(() => choice.visible)
        const remember = findChild(mic, "rememberHD")
        mouseClick(remember)
        verify(!remember.enabledValue)
        bridge.publish(test, Object.assign({}, bridge.state, {current: "second"}))
        verify(remember.enabledValue)
        verify(!choice.visible)
        compare(bridge.commands.length, 0)
    }

    function test_restore_during_hd_press_data() {
        return [{tag: "mouse"}, {tag: "keyboard"}]
    }

    function test_restore_during_hd_press(data) {
        bridge.publish(test, Object.assign({}, bridge.state, {rememberedHD: "stereo"}))
        verify(waitForPolish(mic))
        const hd = findChild(mic, "hdMic")
        compare(hd.title, bridge.translate("Set up…"))
        const keyboard = data.tag === "keyboard"
        if (keyboard) hd.forceActiveFocus(Qt.TabFocusReason)
        keyboard ? keyPress(Qt.Key_Space) : mousePress(hd)
        verify(hd.pressed)
        bridge.publish(test, Object.assign({}, bridge.state, {revision: 2, hdMic: "opening"}))
        keyboard ? keyRelease(Qt.Key_Space) : mouseRelease(hd)
        compare(bridge.commands, [])
        compare(hd.title, bridge.translate("Turn off HD"))
        verify(hd.enabled)
        mouseClick(hd)
        compare(bridge.commands, [["first", "hdMic", "0"]])
    }
}
