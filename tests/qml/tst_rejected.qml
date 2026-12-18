import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "RejectedSettings"
    when: windowShown
    visible: true
    width: 380
    height: 750
    property int commands: 0
    property string lastAmount: ""
    property bool deferReply: false
    property var pendingReply: null

    Pods.Bridge {
        id: bridge
        state: ({
            status: "ready", current: "demo-0", language: 1, duckMode: 0, duck: 0,
            modes: [2,3,4], device: {
                model: { controls: ["level", "conversation", "chime", "press"] },
                settings: {level: 50, mode: 4, chime: 50, press: 0}
            }
        })
        function watch() {}
        function call(method, args, callback) {
            test.commands++
            test.lastAmount = args[args.length - 1]
            if (test.deferReply) test.pendingReply = callback
            else callback({isError: true, error: {message: "Command failed"}})
        }
    }

    Pods.LanguagePicker { id: language; api: bridge; width: test.width }
    Pods.Playback { id: playback; api: bridge; width: test.width }
    Pods.Hardware { id: hardware; api: bridge; width: test.width }
    Pods.Listening { id: listening; api: bridge; width: test.width }

    function showPage(page) {
        for (const item of [language, playback, hardware, listening]) item.visible = item === page
        waitForRendering(page, 100)
        commands = 0
    }

    function hasMessage(text) {
        return listening.children.some(item => item.visible && item.text === bridge.translate(text))
    }

    function test_off_mode_hearing_warning_tracks_the_pair_and_confirmed_mode() {
        const original = bridge.state
        const warning = "Selecting Off turns off Hearing Protection where available."
        try {
            for (const language of [1, 2]) {
                showPage(playback)
                const model = { controls: ["mode", "allowOff"] }
                bridge.state = {status:"ready", current:"pro2", language, modes:[2,3], device:{model, settings:{}}}
                const toggle = findChild(playback, "allowOff")
                compare(toggle.Accessible.description, bridge.translate(warning))
                verify(toggle.text.endsWith(bridge.translate("widget default")))
                verify(!findChild(listening, "mode1").enabled)
                showPage(listening)
                verify(!hasMessage(warning))
                bridge.state = {status:"ready", current:"pro3", language, modes:[1,2,3], device:{model, settings:{allowOff:1, mode:3}}}
                compare(findChild(listening, "mode1").Accessible.description, bridge.translate(warning))
                verify(!hasMessage(warning))
                bridge.state = Object.assign({}, bridge.state, {device:{model, settings:{allowOff:1, mode:1}}})
                verify(hasMessage(warning))
                bridge.state = {status:"offline", current:"pro3", language}
                verify(!hasMessage(warning))
                bridge.state = {status:"ready", current:"pro3", language, modes:[2,3], device:{model, settings:{}}}
                verify(!hasMessage(warning))
                verify(!findChild(listening, "mode1").enabled)
                bridge.state = {status:"ready", current:"max", language, modes:[1,2,3],
                    device:{model:{controls:["mode"]}, settings:{mode:1}}}
                verify(!hasMessage(warning))
                compare(findChild(listening, "mode1").Accessible.description, "")
                compare(commands, 0)
            }
        } finally {
            bridge.state = original
        }
    }

    function test_unconfirmed_listening_permissions() {
        const oneUnconfirmed = "AirPods haven’t confirmed noise cancellation with one AirPod."
        const offUnconfirmed = "AirPods haven’t confirmed that Off mode is available."
        showPage(listening)
        const original = bridge.state
        function report(settings, sent, modes) {
            bridge.state = {status:"ready", current:"demo-0", modes, device:{
                model:{controls:["mode","one","allowOff","level"]}, worn:1, settings, sent}}
        }
        try {
            report({one:0, mode:3}, {one:1}, [3])
            verify(hasMessage(oneUnconfirmed))
            verify(!findChild(listening, "mode2").enabled)
            report({one:1, mode:3}, {allowOff:1}, [3,2,4])
            verify(findChild(listening, "mode2").enabled)
            verify(!findChild(listening, "mode1").enabled)
            verify(hasMessage(offUnconfirmed))
            report({one:1, allowOff:1, mode:3}, {}, [3,2,4,1])
            verify(findChild(listening, "mode1").enabled)
            verify(!hasMessage(offUnconfirmed))
            // Rapid off/on can leave a previous positive report on screen.
            const previous = {one:1, allowOff:1, mode:3}
            report(previous, {one:0, allowOff:0}, [3])
            verify(!findChild(listening, "mode2").enabled)
            verify(!findChild(listening, "mode1").enabled)
            report(previous, {one:1}, [3,2,4,1])
            verify(hasMessage(oneUnconfirmed))
            report(previous, {allowOff:1}, [3,2,4,1])
            verify(hasMessage(offUnconfirmed))
            report({one:0, allowOff:0, mode:3}, {}, [3])
            verify(hasMessage("Wear both AirPods or turn on Noise Cancellation with One AirPod in Audio and playback."))
            compare(commands, 0)
        } finally {
            bridge.state = original
        }
    }

    function test_permission_after_reconnect_data() {
        return [
            {tag:"off", key:"allowOff", mode:1, message:"AirPods haven’t confirmed that Off mode is available."},
            {tag:"anc", key:"one", mode:2, message:"AirPods haven’t confirmed noise cancellation with one AirPod."}
        ]
    }

    function test_permission_after_reconnect(data) {
        const original = bridge.state
        const {key, mode, message} = data
        const model = {controls:["mode", key]}
        const saved = {[key]:1}
        function report(current, settings, modes, savedControls) {
            bridge.state = {status:"ready", current, modes, savedControls, device:{model, worn:1, settings}}
        }
        try {
            showPage(listening)
            report("first", {[key]:1, mode:3}, [3,mode], saved)
            const toggle = findChild(playback, key)
            const choice = findChild(listening, "mode" + mode)
            verify(toggle.enabledValue && choice.enabled && !choice.selected)
            bridge.state = {status:"offline", current:"first"}
            report("first", {mode:3}, [3], saved)
            verify(toggle.enabledValue && toggle.text.endsWith(bridge.translate("saved")))
            verify(!choice.enabled && hasMessage(message), "A saved permission is still unconfirmed")
            report("second", {mode:3}, [3], {})
            verify(!toggle.enabledValue && !choice.enabled && !hasMessage(message))
            report("first", {[key]:0, mode:3}, [3], saved)
            verify(!toggle.enabledValue && !choice.enabled && !hasMessage(message))
            report("first", {[key]:1, mode:3}, [3,mode], saved)
            verify(toggle.enabledValue && choice.enabled && !choice.selected && !hasMessage(message))
            compare(commands, 0)
        } finally {
            bridge.state = original
        }
    }

    function test_adaptive_feedback() {
        showPage(listening)
        const original = bridge.state
        try {
            for (const mode of [4, 2, 3]) {
                bridge.state = Object.assign({}, original, {
                    device: Object.assign({}, original.device, {sent: {level: 55, mode}})
                })
                compare(hasMessage("Adaptive level sent"), mode === 4)
            }
        } finally {
            bridge.state = original
        }
    }

    function test_restored_adaptive_level_becomes_unconfirmed() {
        showPage(listening)
        const original = bridge.state
        const slider = findChild(listening, "noiseAllowed")
        const marked = status => slider.Accessible.name.endsWith(" · " + bridge.translate(status))
        try {
            // A reconnect restores the level without a local edit or a device report.
            bridge.state = Object.assign({}, original, {
                device: Object.assign({}, original.device, {sent: {level: 55, mode: 4}})
            })
            verify(marked("sent") && hasMessage("Adaptive level sent"))
            tryVerify(() => marked("unconfirmed"), 5500)
            verify(!hasMessage("Adaptive level sent"))
            verify(listening.children.some(item => item.visible && item.text === slider.Accessible.name))
            compare(commands, 0)
        } finally {
            bridge.state = original
        }
    }

    function test_picker_data() {
        return [
            {tag: "languagePicker", page: language},
            {tag: "duckMode", page: playback},
            {tag: "duck", page: playback},
            {tag: "press", page: hardware}
        ]
    }
    function test_picker(data) {
        showPage(data.page)
        const field = findChild(data.page, data.tag)
        const original = field.currentIndex
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        compare(commands, 1)
        compare(field.currentIndex, original)
    }

    function test_drag_data() {
        return [{tag: "chime", page: hardware}, {tag: "noiseAllowed", page: listening}]
    }
    function test_drag(data) {
        showPage(data.page)
        const slider = findChild(data.page, data.tag)
        verify(slider.visible)
        mouseClick(slider, slider.width * 0.8, slider.height / 2)
        compare(commands, 1)
        compare(slider.value, 50)
    }

    function test_unchanged_data() { return test_drag_data() }
    function test_unchanged(data) {
        showPage(data.page)
        const slider = findChild(data.page, data.tag)
        mouseClick(slider, slider.width / 2 + (data.tag === "chime" ? 1 : 0), slider.height / 2)
        compare(commands, 0)
    }

    function test_slider_sent_before_earlier_report_data() {
        return [
            {tag: "chime", page: hardware, key: "chime", initial: 50, first: 51, second: 52, third: 53},
            {tag: "noiseAllowed", page: listening, key: "level", initial: undefined, first: 49, second: 48, third: 47}
        ]
    }

    function test_slider_sent_before_earlier_report(data) {
        const original = bridge.state
        const slider = findChild(data.page, data.tag)
        function report(value, hint) {
            const settings = {mode: 4}
            if (value !== undefined) settings[data.key] = value
            const sent = hint === undefined ? {} : {[data.key]: hint}
            bridge.state = Object.assign({}, original, {
                language: 0, savedControls: {},
                device: {model: original.device.model, settings, sent}
            })
        }
        function right(expected) {
            keyClick(Qt.Key_Right)
            compare(lastAmount, String(expected))
            pendingReply({isError: false})
        }
        function checkSent(expected) {
            compare(slider.Accessible.name.endsWith(bridge.translate("sent")), expected)
            if (data.key === "level") compare(hasMessage("Adaptive level sent"), expected)
        }
        try {
            deferReply = true
            report(data.initial)
            showPage(data.page)
            slider.forceActiveFocus()
            compare(slider.value, 50)
            right(data.first)
            right(data.second)
            // Wait can publish the latest send before the first device report.
            report(data.initial, data.second)
            report(data.first)
            compare(slider.value, 52)
            checkSent(true)
            right(data.third)
            compare(commands, 3)
            report(data.first, data.third)
            report(data.third)
            checkSent(false)
            report(data.second)
            compare(slider.value, 52, "After confirmation an earlier value is a fresh change")

            right(data.third)
            report(data.second, data.third)
            report(data.second)
            compare(slider.value, 52, "A device report can repeat the previous value")
            checkSent(false)
            compare(commands, 4)
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function test_cycle_apply_belongs_to_the_submitted_draft() {
        const original = bridge.state
        const apply = findChild(hardware, "applyCycle")
        const adaptive = findChild(hardware, "cycle8")
        function selectPair(id) {
            bridge.state = {status:"ready", current:id, cycle_mask:14, savedControls:{},
                device:{model:{controls:["cycle"]}, settings:{}}}
        }
        try {
            deferReply = true
            selectPair("demo-0")
            showPage(hardware)
            mouseClick(adaptive)
            mouseClick(apply)
            compare(commands, 1)
            pendingReply({isError:false})
            verify(adaptive.checked, "Keep the new cycle until the state arrives")

            selectPair("demo-1")
            mouseClick(adaptive)
            mouseClick(adaptive)
            verify(apply.enabled, "An explicit choice can match the default")
            mouseClick(apply)
            compare(commands, 2)
            selectPair("demo-0")
            mouseClick(adaptive)
            mouseClick(adaptive)
            verify(apply.enabled)
            pendingReply({isError:false})
            verify(apply.enabled, "A late reply cannot erase another pair's draft")
            mouseClick(apply)
            compare(commands, 3)
            pendingReply({isError:false})
            verify(!apply.enabled, "The accepted default no longer needs Apply")
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function test_cycle_edit_after_apply_data() {
        return [{tag:"before-reply", late:true}, {tag:"after-reply"},
                {tag:"sent", sent:true}, {tag:"sent-before-reply", sent:true, early:true},
                {tag:"applied-again", again:true}]
    }

    function test_cycle_edit_after_apply(data) {
        const original = bridge.state
        const apply = findChild(hardware, "applyCycle")
        const anc = findChild(hardware, "cycle2")
        function report(value, sent = {}) {
            bridge.state = {status:"ready", current:"demo-0", cycle_mask:14,
                device:{model:{controls:["cycle"]}, settings:{cycle:value}, sent}}
        }
        try {
            deferReply = true
            report(6)
            showPage(hardware)
            mouseClick(findChild(hardware, "cycle8"))
            mouseClick(apply)
            compare(lastAmount, "14")
            if (!data.late) pendingReply({isError:false})
            mouseClick(anc)
            verify(!anc.checked && apply.enabled)
            if (data.again) mouseClick(apply)
            if (data.sent) report(6, {cycle:14})
            else report(14)
            if (data.late) pendingReply({isError:false})
            compare(commands, data.again ? 2 : 1)
            verify(!anc.checked && apply.enabled)
            if (!data.again) mouseClick(apply)
            compare(lastAmount, "12")
            if (data.early) report(6, {cycle:12})
            pendingReply({isError:false})
            if (data.sent) {
                if (!data.early) report(6, {cycle:12})
                report(14)
                verify(!anc.checked, "A sent hint does not confirm the second Apply")
                mouseClick(anc)
                mouseClick(findChild(hardware, "cycle4"))
                report(12)
                verify(apply.enabled, "An older device report must not erase the next edit")
                mouseClick(apply)
                compare(lastAmount, "10")
                pendingReply({isError:false})
                report(10)
            } else report(12)
            verify(!apply.enabled)
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function reportCycle(value) {
        bridge.state = {status:"ready", current:"demo-0", cycle_mask:14, savedControls:{},
            device:{model:{controls:["cycle"]}, settings:value === undefined ? {} : {cycle:value}}}
    }

    function test_accessible_cycle_toggle() {
        const original = bridge.state
        const adaptive = findChild(hardware, "cycle8")
        const apply = findChild(hardware, "applyCycle")
        try {
            reportCycle(6)
            showPage(hardware)
            adaptive.Accessible.toggleAction()
            verify(apply.enabled, "Adding Adaptive must enable Apply")
            verify(adaptive.checked)
            adaptive.Accessible.toggleAction()
            verify(!adaptive.checked && !apply.enabled)
            adaptive.Accessible.toggleAction()
            compare(commands, 0)
            mouseClick(apply)
            compare(commands, 1)
            compare(lastAmount, "14")
            hardware.visible = false
            adaptive.Accessible.toggleAction()
            hardware.visible = true
            verify(!adaptive.checked && !apply.enabled)
        } finally {
            hardware.visible = true
            bridge.state = original
        }
    }

    function test_cycle_reversal_data() {
        return [{tag:"pending", late:true}, {tag:"accepted"}, {tag:"retry", reject:true},
                {tag:"reopen-pending", reopen:true, late:true},
                {tag:"reopen-accepted", reopen:true}, {tag:"reopen-missing", reopen:true, missing:true},
                {tag:"first-rejected", firstRejected:true}, {tag:"missing", missing:true}]
    }

    function test_cycle_reversal(data) {
        const original = bridge.state
        const apply = findChild(hardware, "applyCycle")
        const adaptive = findChild(hardware, "cycle8")
        const failure = {isError:true, error:{message:"Command failed"}}
        try {
            deferReply = true
            reportCycle(data.missing ? undefined : 6)
            showPage(hardware)
            mouseClick(adaptive)
            mouseClick(apply)
            compare(lastAmount, "14")
            const first = pendingReply
            if (!data.late && !data.firstRejected) first({isError:false})
            if (data.reopen) {
                const anc = findChild(hardware, "cycle2")
                mouseClick(anc)
                verify(!anc.checked)
                hardware.visible = false
                hardware.visible = true
                verify(adaptive.checked, "Restore the submitted cycle on return")
                verify(anc.checked, "Discard edits made after Apply")
                compare(commands, 1)
            }
            mouseClick(adaptive)
            verify(!adaptive.checked)
            if (data.firstRejected) {
                first(failure)
                verify(!apply.enabled)
                return
            }
            mouseClick(apply)
            compare(commands, 2, "Allow restoring the original cycle before the first report")
            compare(lastAmount, "6")
            if (data.reject) {
                pendingReply(failure)
                verify(apply.enabled)
                mouseClick(apply)
                compare(commands, 3)
                compare(lastAmount, "6")
            }
            pendingReply({isError:false})
            verify(!apply.enabled, "The accepted reversal no longer needs Apply")
            if (data.late) first({isError:false})
            if (data.reopen) {
                hardware.visible = false
                hardware.visible = true
            }
            reportCycle(14)
            verify(!adaptive.checked, "The first report must not undo the reversal")
            reportCycle(6)
            verify(!apply.enabled)
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function test_cycle_repeated_apply_shares_one_report() {
        const original = bridge.state
        const apply = findChild(hardware, "applyCycle")
        const adaptive = findChild(hardware, "cycle8")
        try {
            deferReply = true
            reportCycle(6)
            showPage(hardware)
            mouseClick(adaptive)
            for (let i = 0; i < 2; ++i) {
                mouseClick(apply)
                compare(commands, i + 1)
                compare(lastAmount, "14")
                pendingReply({isError:false})
            }
            reportCycle(14)
            verify(adaptive.checked && !apply.enabled)
            reportCycle(6)
            verify(!adaptive.checked && !apply.enabled, "A fresh report must replace the confirmed cycle")
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function test_saved_cycle_waits_for_off_permission() {
        const original = bridge.state
        const off = findChild(hardware, "cycle1")
        function report(permission, mask) {
            bridge.state = {status:"ready", current:"demo-0", cycle_mask:mask,
                savedControls:{allowOff:1, cycle:7}, device:{
                    model:{controls:["cycle","allowOff"]}, settings:{allowOff:permission}}}
        }
        try {
            report(0, 14)
            showPage(hardware)
            verify(!off.visible && !off.checked)
            report(1, 15)
            verify(off.visible && off.checked)
            verify(!findChild(hardware, "applyCycle").enabled)
            compare(commands, 0)
        } finally {
            bridge.state = original
        }
    }

    function test_cycle_rejection_missing_report_and_reconnect() {
        const original = bridge.state
        const apply = findChild(hardware, "applyCycle")
        const adaptive = findChild(hardware, "cycle8")
        const state = {status:"ready", current:"demo-0", cycle_mask:14,
            device:{model:{controls:["cycle"]}, settings:{cycle:6}}}
        try {
            deferReply = true
            bridge.state = state
            showPage(hardware)
            mouseClick(adaptive)
            mouseClick(apply)
            pendingReply({isError:true, error:{message:"Command failed"}})
            verify(adaptive.checked && apply.enabled, "Keep a rejected edit for retry")
            mouseClick(apply)
            pendingReply({isError:false})
            bridge.state = Object.assign({}, state)
            verify(adaptive.checked)
            tryCompare(adaptive, "checked", false, 5500)
            verify(!apply.enabled)
            compare(commands, 2)

            mouseClick(adaptive)
            mouseClick(apply)
            hardware.visible = false
            bridge.state = Object.assign({}, state, {status:"offline"})
            bridge.state = state
            hardware.visible = true
            pendingReply({isError:false})
            verify(!adaptive.checked && !apply.enabled)
            compare(commands, 3)
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function test_unrelated_update_between_keys_data() {
        return [
            {tag: "languagePicker", page: language, start: 0, amount: "2"},
            {tag: "duck", page: playback, start: 0, amount: "25"},
            {tag: "duckMode", page: playback, start: 1, amount: "1", reverse: true}
        ]
    }

    function test_unrelated_update_between_keys(data) {
        const original = bridge.state
        try {
            deferReply = true
            bridge.state = Object.assign({}, original, {language: 0, duckMode: data.start})
            showPage(data.page)
            const field = findChild(data.page, data.tag)
            field.forceActiveFocus()
            keyClick(Qt.Key_Down)
            pendingReply({isError: false})
            // Wait can deliver an older volume change after SetFor succeeds.
            bridge.state = Object.assign({}, bridge.state, {volume: 46})
            compare(field.currentIndex, data.start + 1)
            keyClick(data.reverse ? Qt.Key_Up : Qt.Key_Down)
            compare(commands, 2)
            compare(lastAmount, data.amount)
            pendingReply({isError: false})
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = {}
            bridge.state = original
        }
    }

    function test_intermediate_picker_report_data() {
        return [
            {tag: "pending", steps: [1, 2], pending: true},
            {tag: "accepted", steps: [1, 2]},
            {tag: "between-keys", steps: [1, 2], early: true},
            {tag: "sent-pending", steps: [1, 2], hint: true, pending: true},
            {tag: "sent-accepted", steps: [1, 2], hint: true},
            {tag: "first-report", steps: [1, 2], missing: true},
            {tag: "first-pending", steps: [1], missing: true, pending: true},
            {tag: "reverse", steps: [1, 0]},
            {tag: "repeat-pending", steps: [1, 2, 1], pending: true},
            {tag: "repeat-accepted", steps: [1, 2, 1]}
        ]
    }

    function test_intermediate_picker_report(data) {
        const original = bridge.state
        const field = findChild(hardware, "press")
        function report(press, sent = {}) {
            bridge.state = Object.assign({}, original, {
                device: Object.assign({}, original.device, {settings: press === undefined ? {} : {press}, sent})
            })
        }
        try {
            deferReply = true
            showPage(hardware)
            if (data.missing) report(undefined)
            field.forceActiveFocus()
            const replies = []
            for (const index of data.steps) {
                keyClick(index > field.currentIndex ? Qt.Key_Down : Qt.Key_Up)
                compare(lastAmount, String(index))
                if (data.hint && commands === 1) {
                    pendingReply({isError: false})
                    report(0, {press: index})
                } else {
                    replies.push(pendingReply)
                    if (data.early && commands === 1) report(index)
                }
            }
            const latest = replies.pop()
            for (const reply of replies) reply({isError: false})
            if (!data.pending) latest({isError: false})

            const target = data.steps[data.steps.length - 1]
            // Neither a sent hint nor an unchanged report confirms the last choice.
            if (!data.early && !data.hint) report(0, data.missing || target === 0 ? {} : {press: target})
            for (const index of data.steps.slice(0, -1)) report(index)
            bridge.state = Object.assign({}, bridge.state, {indicator: true})
            compare(field.currentIndex, target)
            keyClick(target === 0 ? Qt.Key_Down : Qt.Key_Up)
            const next = target === 0 ? 1 : target - 1
            compare(lastAmount, String(next))
            compare(commands, data.steps.length + 1)
            if (data.pending) latest({isError: false})
            pendingReply({isError: false})
            report(target)
            compare(field.currentIndex, next)
            report(next)
            report(2)
            compare(field.currentIndex, 2)
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function test_picker_language_during_command() {
        const original = bridge.state
        try {
            deferReply = true
            showPage(hardware)
            const field = findChild(hardware, "press")
            field.forceActiveFocus()
            keyClick(Qt.Key_Down)
            compare(field.currentIndex, 1)
            bridge.state = Object.assign({}, original, {language:2})
            waitForRendering(hardware, 100)
            const translated = findChild(hardware, "press")
            verify(translated.activeFocus, "Language change lost keyboard focus")
            compare(translated.currentIndex, 1)
            compare(translated.currentText, bridge.translate("Slower"))
            pendingReply({isError:true, error:{message:"Command failed"}})
            compare(translated.currentIndex, 0)
            compare(bridge.lastError, "Command failed")

            keyClick(Qt.Key_Down)
            // The state notification can arrive before the command reply.
            bridge.state = Object.assign({}, original, {device:Object.assign({}, original.device,
                {settings:{press:1}})})
            pendingReply({isError:false})
            compare(translated.currentIndex, 1)
            compare(translated.currentText, "Slower")
            compare(commands, 2)
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    property Transition pickerExit: Transition { PauseAnimation { duration: 100 } }

    function test_cancel_picker_with_pending_choice() {
        showPage(hardware)
        const field = findChild(hardware, "press")
        const exit = field.popup.exit
        field.popup.exit = pickerExit
        deferReply = true
        try {
            field.forceActiveFocus()
            keyClick(Qt.Key_Down)
            compare(field.currentIndex, 1)
            keyClick(Qt.Key_Space)
            tryCompare(field.popup, "opened", true)
            keyClick(Qt.Key_Down)
            compare(field.highlightedIndex, 2)
            keyClick(Qt.Key_Escape)
            verify(!field.popup.opened && field.popup.visible)
            keyClick(Qt.Key_Return)
            compare(commands, 1)
            compare(field.currentIndex, 1)
            pendingReply({isError: true, error: {message: "Command failed"}})
            compare(field.currentIndex, 0)
        } finally {
            field.popup.close()
            tryCompare(field.popup, "visible", false)
            field.popup.exit = exit
            deferReply = false
            pendingReply = null
        }
    }

    function test_picker_popup_session_data() {
        return [{tag: "switch"}, {tag: "reconnect"}, {tag: "refresh"}]
    }

    function test_picker_popup_session(data) {
        const original = bridge.state
        showPage(hardware)
        const field = findChild(hardware, "press")
        const exit = field.popup.exit
        field.popup.exit = pickerExit
        try {
            field.forceActiveFocus()
            keyClick(Qt.Key_Space)
            tryCompare(field.popup, "opened", true)
            keyClick(Qt.Key_Down)
            compare(field.highlightedIndex, 1)

            if (data.tag === "reconnect") {
                bridge.state = Object.assign({}, original, {status: "offline"})
                compare(field.popup.opened, false)
            }
            bridge.state = Object.assign({}, original, {
                current: data.tag === "switch" ? "demo-1" : original.current,
                device: Object.assign({}, original.device, {settings: {}})
            })
            const sameSession = data.tag === "refresh"
            const open = field.popup.opened
            verify(field.popup.visible)
            keyClick(Qt.Key_Return)
            compare(commands, sameSession ? 1 : 0)
            if (sameSession) compare(lastAmount, "1")
            compare(open, sameSession)
            compare(field.currentIndex, 0)
            tryCompare(field.popup, "visible", false)
            if (!sameSession) {
                field.forceActiveFocus()
                keyClick(Qt.Key_Down)
                compare(commands, 1)
            }
        } finally {
            field.popup.close()
            tryCompare(field.popup, "visible", false)
            field.popup.exit = exit
            bridge.state = original
        }
    }

    function test_picker_rejection_after_readback_expires() {
        deferReply = true
        try {
            showPage(hardware)
            const field = findChild(hardware, "press")
            field.forceActiveFocus()
            keyClick(Qt.Key_Down)
            pendingReply({isError: false})
            keyClick(Qt.Key_Down)
            wait(4400)
            compare(field.currentIndex, 2)
            pendingReply({isError: true, error: {message: "Command failed"}})
            compare(field.currentIndex, 0)
            keyClick(Qt.Key_Down)
            compare(lastAmount, "1")
            pendingReply({isError: true, error: {message: "Command failed"}})
        } finally {
            deferReply = false
            pendingReply = null
        }
    }

    function test_picker_reconnect_and_missing_report() {
        const original = bridge.state
        try {
            deferReply = true
            showPage(hardware)
            const field = findChild(hardware, "press")
            field.forceActiveFocus()
            keyClick(Qt.Key_Down)
            compare(field.currentIndex, 1)
            const oldReply = pendingReply
            bridge.state = Object.assign({}, original, {status:"offline"})
            bridge.state = original
            compare(field.currentIndex, 0)
            field.forceActiveFocus()
            keyClick(Qt.Key_Down)
            compare(commands, 2)
            oldReply({isError:true, error:{message:"Device changed"}})
            compare(field.currentIndex, 1)
            pendingReply({isError:false})
            tryCompare(field, "currentIndex", 0, 5500)
            compare(commands, 2, "Do not repeat a setting when no report arrives")
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = original
        }
    }

    function test_picker_resyncs_on_pair_switch_and_unchanged_state() {
        const originalState = bridge.state
        try {
            deferReply = true
            pendingReply = null
            showPage(hardware)
            const field = findChild(hardware, "press")
            compare(field.currentIndex, 0)
            field.forceActiveFocus()
            keyClick(Qt.Key_Down)
            compare(commands, 1)
            compare(field.currentIndex, 1)
            // Switch to another pair whose press is also 0 while command is in flight.
            bridge.state = Object.assign({}, originalState, {current: "demo-1"})
            compare(field.currentIndex, 0, "picker kept previous pair selection")
            pendingReply({isError: false})
            compare(field.currentIndex, 0)
            // Accepted command whose subsequent state snapshot still reports 0 must resync.
            keyClick(Qt.Key_Down)
            compare(commands, 2)
            compare(field.currentIndex, 1)
            pendingReply({isError: false})
            bridge.state = Object.assign({}, bridge.state)
            compare(field.currentIndex, 0, "picker did not resync with unchanged report")
        } finally {
            deferReply = false
            pendingReply = null
            bridge.state = originalState
        }
    }
}
