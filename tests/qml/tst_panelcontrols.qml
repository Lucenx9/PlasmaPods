import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "PanelControls"
    when: windowShown
    width: 402
    height: 562
    visible: true

    property var commands: []
    property string rejectImmediately: ""
    property var deliver
    readonly property var slider: findChild(panel, "volume")
    readonly property var percentage: findChild(panel, "volumeLabel")
    readonly property var mute: findChild(panel, "mute")

    Pods.Bridge {
        id: bridge
        function call(method, args, callback) {
            if (method === "Wait") test.deliver = callback
            else if (args[1] === test.rejectImmediately) callback({isError: true, error: {message: "Command failed"}})
            else test.commands.push({method, args, reply: callback})
        }
    }
    Pods.ModeOsd { id: osd; api: bridge }
    Pods.PanelButton {
        id: icon
        width: 32
        height: 32
        vertical: false
        scrollEnabled: bridge.ready && bridge.outputChoice.available
        wheelSession: bridge.outputChoice.session
        middleGuard: bridge.panelMiddleGuard
        onVolumeScrolled: steps => bridge.stepVolume(steps)
        onMiddleClicked: bridge.panelMiddleClick()
    }
    Pods.Panel { id: panel; api: bridge; y: 40; width: 402; height: 522 }

    SignalSpy { id: volumeOsd; target: osd; signalName: "showVolume" }
    SignalSpy { id: textOsd; target: osd; signalName: "show" }

    function pro2(mode = 2, overrides = {}) {
        const controls = ["mode", "level", "cycle", "allowOff", "one"]
        const settings = mode == null ? {} : {mode}
        return Object.assign({
            status: "ready",
            current: "demo-0",
            name: "AirPods Pro 2",
            pairs: [{id: "demo-0", name: "AirPods Pro 2", connected: true}],
            revision: 10,
            volume: 50,
            muted: false,
            modes: [1, 2, 3, 4],
            savedControls: {},
            device: {
                model: {name: "AirPods Pro 2", number: "A3048", controls},
                settings,
                pendingEdits: {}
            }
        }, overrides)
    }

    function basicAirPods(overrides = {}) {
        return Object.assign({
            status: "ready",
            current: "demo-0",
            name: "AirPods 2",
            pairs: [{id: "demo-0", name: "AirPods 2", connected: true}],
            revision: 10,
            volume: 50,
            muted: false,
            modes: [],
            savedControls: {},
            device: {
                model: {name: "AirPods 2", number: "A2032", controls: ["microphone"]},
                settings: {},
                pendingEdits: {}
            }
        }, overrides)
    }

    function publish(state) {
        tryVerify(() => !!deliver)
        const reply = deliver
        deliver = null
        reply({value: JSON.stringify(state)})
    }

    function init() {
        commands = []
        rejectImmediately = ""
        volumeOsd.clear()
        textOsd.clear()
        publish(pro2())
        verify(waitForPolish(test.Window.window))
    }

    function cleanup() {
        publish({status: "offline", current: "demo-0"})
    }

    function scroll(dy) {
        mouseWheel(icon, icon.width / 2, icon.height / 2, 0, dy)
    }

    function middleClick() {
        mouseClick(icon, icon.width / 2, icon.height / 2, Qt.MiddleButton)
    }

    function accept(index, revision) {
        commands[index].reply({value: String(revision)})
    }

    function reject(index, message = "Audio output unavailable") {
        commands[index].reply({isError: true, error: {message}})
    }

    function test_wheel_volume_steps_clamps_and_updates_popup() {
        publish({status: "offline", current: "demo-0"})
        scroll(120)
        compare(commands.length, 0)
        compare(volumeOsd.count, 0)

        publish(pro2(2, {revision: 11, volume: null}))
        scroll(120)
        compare(commands.length, 0)
        compare(volumeOsd.count, 0)

        publish(pro2(2, {revision: 12, volume: 50, muted: false}))
        scroll(120)
        compare(commands.map(c => [c.method, ...c.args]), [["SetFor", "demo-0", "volume", "55"]])
        compare(slider.value, 55)
        compare(percentage.text, "55%")
        compare(volumeOsd.count, 1)
        compare(Array.from(volumeOsd.signalArguments[0]), [55, "AirPods Pro 2", "audio-headphones"])
        accept(0, 13)
        publish(pro2(2, {revision: 13, volume: 55, muted: false}))

        scroll(-120)
        compare(commands[1].args, ["demo-0", "volume", "50"])
        accept(1, 14)
        publish(pro2(2, {revision: 14, volume: 50, muted: false}))

        // Clamping at 100 sends once, and scrolling past the stop still shows OSD.
        publish(pro2(2, {revision: 15, volume: 98, muted: false}))
        scroll(120)
        compare(commands[2].args, ["demo-0", "volume", "100"])
        compare(Array.from(volumeOsd.signalArguments[volumeOsd.count - 1]), [100, "AirPods Pro 2", "audio-headphones"])
        accept(2, 16)
        publish(pro2(2, {revision: 16, volume: 100, muted: false}))
        const beforeMax = commands.length
        scroll(120)
        compare(commands.length, beforeMax)
        compare(Array.from(volumeOsd.signalArguments[volumeOsd.count - 1]), [100, "AirPods Pro 2", "audio-headphones"])

        // Clamping at 0 while unmuted uses text OSD ("0%") instead of "Muted", with no redundant writes.
        publish(pro2(2, {revision: 17, volume: 3, muted: false}))
        scroll(-120)
        compare(commands[commands.length - 1].args, ["demo-0", "volume", "0"])
        compare(textOsd.count, 1)
        compare(Array.from(textOsd.signalArguments[0]), ["AirPods Pro 2 · 0%", "audio-headphones"])
        accept(commands.length - 1, 18)
        publish(pro2(2, {revision: 18, volume: 0, muted: false}))
        const beforeMin = commands.length
        scroll(-120)
        compare(commands.length, beforeMin)
        compare(textOsd.count, 2)
        compare(Array.from(textOsd.signalArguments[1]), ["AirPods Pro 2 · 0%", "audio-headphones"])
    }

    function test_wheel_unmutes_when_scrolling_up_and_handles_rejection() {
        publish(pro2(2, {revision: 11, volume: 50, muted: true}))
        // Scrolling down while muted keeps mute active and shows muted OSD.
        scroll(-120)
        compare(commands.map(c => c.args), [["demo-0", "volume", "45"]])
        compare(Array.from(volumeOsd.signalArguments[0]), [0, "AirPods Pro 2", "audio-volume-muted"])
        accept(0, 12)
        publish(pro2(2, {revision: 12, volume: 45, muted: true}))

        // Scrolling up while muted raises volume and unmutes.
        scroll(120)
        compare(commands.slice(1).map(c => c.args), [
            ["demo-0", "volume", "50"],
            ["demo-0", "mute", "0"]
        ])
        compare(mute.Accessible.name, bridge.translate("Mute"))
        compare(Array.from(volumeOsd.signalArguments[1]), [50, "AirPods Pro 2", "audio-headphones"])
        // If unmute fails while a queued volume step drains, OSD reverts to muted and error survives.
        scroll(120)
        reject(2, "Audio output unavailable")
        compare(Array.from(volumeOsd.signalArguments[volumeOsd.count - 1]), [0, "AirPods Pro 2", "audio-volume-muted"])
        compare(bridge.lastError, "Audio output unavailable")
        accept(1, 13)
        compare(commands[3].args, ["demo-0", "volume", "55"])
        compare(bridge.lastError, "Audio output unavailable")
        accept(3, 14)
        publish(pro2(2, {revision: 14, volume: 55, muted: true}))

        // At 100% and muted, scrolling up still unmutes without a redundant volume write.
        publish(pro2(2, {revision: 15, volume: 100, muted: true}))
        scroll(120)
        compare(commands.slice(4).map(c => c.args), [["demo-0", "mute", "0"]])
        compare(Array.from(volumeOsd.signalArguments[volumeOsd.count - 1]), [100, "AirPods Pro 2", "audio-headphones"])
        accept(4, 16)

        // When an older service omits muted, scrolling up only changes volume.
        publish(pro2(2, {revision: 17, volume: 40, muted: null}))
        scroll(120)
        compare(commands.slice(5).map(c => c.args), [["demo-0", "volume", "45"]])
    }

    function test_wheel_coalesces_rapid_scrolls_and_handles_reversals_data() {
        return [{tag: "current"}, {tag: "legacy", legacy: true}]
    }
    function test_wheel_coalesces_rapid_scrolls_and_handles_reversals(data) {
        const rev = n => data.legacy ? undefined : n
        publish(pro2(2, {revision: rev(11), volume: 50, muted: false}))
        // Rapidly spin 4 notches before the first reply arrives; popup and OSD stay in sync.
        scroll(120)
        scroll(120)
        scroll(120)
        scroll(120)
        compare(commands.map(c => c.args), [["demo-0", "volume", "55"]])
        compare(slider.value, 70)
        compare(percentage.text, "70%")
        compare(volumeOsd.count, 4)
        compare(volumeOsd.signalArguments[3][0], 70)
        accept(0, data.legacy ? "ok" : 12)
        compare(commands.map(c => c.args), [
            ["demo-0", "volume", "55"],
            ["demo-0", "volume", "70"]
        ])
        accept(1, data.legacy ? "ok" : 13)
        publish(pro2(2, {revision: rev(13), volume: 70, muted: false}))

        // Reversing back to 70 while 75 is in flight must send 70 even on legacy services.
        scroll(120)
        scroll(-120)
        compare(commands.length, 3)
        compare(commands[2].args, ["demo-0", "volume", "75"])
        accept(2, data.legacy ? "ok" : 14)
        compare(commands.length, 4)
        compare(commands[3].args, ["demo-0", "volume", "70"])
        accept(3, data.legacy ? "ok" : 15)
        publish(pro2(2, {revision: rev(15), volume: 70, muted: false}))

        // Legacy reply gap: after "ok" arrives before Wait, relative wheel & slider edits use the accepted level.
        if (data.legacy) {
            scroll(120)
            accept(4, "ok")
            scroll(-120)
            compare(commands[5].args, ["demo-0", "volume", "70"])
            accept(5, "ok")
            publish(pro2(2, {revision: undefined, volume: 70, muted: false}))
            slider.value = 20
            accept(6, "ok")
            scroll(120)
            compare(commands[7].args, ["demo-0", "volume", "25"])
            accept(7, "ok")
            publish(pro2(2, {revision: undefined, volume: 70, muted: false}))
        } else {
            // Revisioned snapshot-first: an older reply after Wait must not override the fresher Reading.
            scroll(120)
            publish(pro2(2, {revision: 17, volume: 20, muted: false}))
            accept(4, 16)
            compare(slider.value, 20)
            scroll(120)
            compare(commands[5].args, ["demo-0", "volume", "25"])
            accept(5, 18)
            publish(pro2(2, {revision: 18, volume: 70, muted: false}))
        }

        const baseCount = commands.length
        // Overshooting and returning to the in-flight target skips a redundant write.
        scroll(120)
        scroll(120)
        scroll(-120)
        accept(baseCount, data.legacy ? "ok" : 19)
        compare(commands.length, baseCount + 1)
        publish(pro2(2, {revision: rev(19), volume: 75, muted: false}))

        // A rejection clears queued follow-ups and corrects the OSD back to the real volume.
        scroll(120)
        scroll(120)
        reject(baseCount + 1)
        compare(commands.length, baseCount + 2)
        compare(bridge.lastError, "Audio output unavailable")
        compare(slider.value, 75)
        compare(Array.from(volumeOsd.signalArguments[volumeOsd.count - 1]), [75, "AirPods Pro 2", "audio-headphones"])
    }

    function test_legacy_panel_then_popup() {
        publish(basicAirPods({revision: undefined}))
        scroll(120)
        middleClick()
        accept(0, "ok")
        accept(1, "ok")
        mouseClick(mute)
        slider.forceActiveFocus()
        keyClick(Qt.Key_Right)
        compare(commands.slice(2).map(c => c.args), [
            ["demo-0", "mute", "0"],
            ["demo-0", "volume", "56"]
        ])
    }

    function test_legacy_snapshot_before_panel_replies() {
        publish(basicAirPods({revision: undefined}))
        scroll(120)
        middleClick()
        publish(basicAirPods({revision: undefined, volume: 20, muted: false}))
        accept(0, "ok")
        accept(1, "ok")
        scroll(120)
        compare(commands.slice(2).map(c => c.args), [["demo-0", "volume", "25"]])
    }

    function test_rejected_follow_up_keeps_legacy_volume() {
        publish(basicAirPods({revision: undefined}))
        scroll(120)
        scroll(120)
        accept(0, "ok")
        reject(1)
        compare(slider.value, 55)
        compare(volumeOsd.signalArguments[volumeOsd.count - 1][0], 55)
        scroll(120)
        compare(commands[2].args, ["demo-0", "volume", "60"])
    }

    function test_immediate_rejection_corrects_feedback_data() {
        return [{tag: "volume"}, {tag: "mute"}, {tag: "volume while muted", muted: true}]
    }
    function test_immediate_rejection_corrects_feedback(data) {
        publish(basicAirPods({muted: !!data.muted}))
        const act = data.tag === "mute" ? middleClick : () => scroll(120)
        rejectImmediately = data.tag === "mute" ? "mute" : "volume"
        act()
        compare(volumeOsd.signalArguments[volumeOsd.count - 1][0], 50)
        compare(bridge.lastError, "Command failed")
        rejectImmediately = ""
        act()
        compare(commands.length, data.muted ? 2 : 1)
        compare(bridge.lastError, "")
    }

    function test_queued_scroll_keeps_mode_error() {
        scroll(120)
        scroll(120)
        middleClick()
        reject(1, "Could not send command")
        accept(0, 11)
        compare(commands[2].args, ["demo-0", "volume", "60"])
        compare(bridge.lastError, "Could not send command")
        middleClick()
        compare(bridge.lastError, "")
    }

    function test_wheel_resets_across_session_changes_data() {
        return [{tag: "switch"}, {tag: "restart"}, {tag: "reconnect"}, {tag: "output-loss"}]
    }
    function test_wheel_resets_across_session_changes(data) {
        scroll(120)
        scroll(120)
        compare(commands.length, 1)
        if (data.tag === "switch") {
            publish(pro2(2, {
                revision: 11,
                current: "demo-1",
                name: "Other AirPods",
                pairs: [{id: "demo-0", name: "AirPods Pro 2", connected: true},
                        {id: "demo-1", name: "Other AirPods", connected: true}],
                volume: 30
            }))
        } else if (data.tag === "restart") {
            publish(pro2(2, {revision: 1, volume: 30}))
        } else if (data.tag === "reconnect") {
            publish(pro2(2, {revision: 12, sessionRevision: 11, volume: 30}))
        } else {
            publish(pro2(2, {revision: 11, volume: null}))
            publish(pro2(2, {revision: 12, volume: 30}))
        }
        // Late reply from the old session must not send the old queued volume.
        accept(0, 100)
        compare(commands.length, 1)
        scroll(120)
        compare(commands[1].args, [data.tag === "switch" ? "demo-1" : "demo-0", "volume", "35"])
    }

    function test_slider_edit_supersedes_wheel_and_never_stalls_it() {
        // Case 1: slider accepted before wheel reply must not leave wheelInFlight stuck.
        scroll(120)
        scroll(120)
        compare(commands.map(c => c.args), [["demo-0", "volume", "55"]])
        slider.value = 30
        compare(commands.map(c => c.args), [
            ["demo-0", "volume", "55"],
            ["demo-0", "volume", "30"]
        ])
        accept(1, 12)
        accept(0, 11)
        // Must not overwrite 30 with stale 60, and further scrolling must still work.
        compare(commands.length, 2)
        scroll(120)
        compare(commands[2].args, ["demo-0", "volume", "35"])
        accept(2, 13)
        publish(pro2(2, {revision: 13, volume: 50, muted: false}))

        // Case 2: wheel to 55, slider back to 50, wheel to 55 again must not drop the second 55.
        scroll(120)
        slider.value = 50
        scroll(120)
        compare(commands.slice(3).map(c => c.args), [
            ["demo-0", "volume", "55"],
            ["demo-0", "volume", "50"],
            ["demo-0", "volume", "55"]
        ])
    }

    function test_legacy_middle_click_waits_for_mode_and_uses_applied_cycle() {
        publish(pro2(3, {revision: undefined}))
        // Choosing the current mode can succeed without publishing a change.
        bridge.modeChoice.select(3)
        accept(0, "ok")
        verify(!bridge.modePending)
        bridge.cycleChoice.select(14)
        accept(1, "ok")
        middleClick()
        compare(commands[2].args, ["demo-0", "remember.mode", "4"])
        accept(2, "ok")
        middleClick()
        compare(commands.length, 3)
        publish(pro2(4, {revision: undefined}))
        middleClick()
        compare(commands[3].args, ["demo-0", "remember.mode", "2"])
    }

    function test_middle_click_cycles_listening_mode() {
        // Unidentified model (ready before 0x1d model packet) must not fall back to mute.
        publish({
            status: "ready", current: "demo-0", name: "AirPods", revision: 10,
            volume: 50, muted: false, modes: [], savedControls: {},
            device: {settings: {}, pendingEdits: {}}
        })
        middleClick()
        compare(commands.length, 0)

        // Without a mode Reading, middle-click does nothing and never falls back to mute.
        publish(pro2(null, {revision: 11}))
        middleClick()
        compare(commands.length, 0)

        // Default cycle (6 = ANC + Transparency) from Off goes to Transparency -> ANC -> Transparency.
        publish(pro2(1, {revision: 12}))
        middleClick()
        compare(commands.map(c => c.args), [["demo-0", "remember.mode", "3"]])
        // While mode is in flight, a second middle-click does nothing and never mutes.
        middleClick()
        compare(commands.length, 1)
        // A rejected mode clears the pending draft and reports the error.
        reject(0, "Could not send command")
        compare(bridge.lastError, "Could not send command")
        verify(!bridge.modePending)
        middleClick()
        compare(commands[1].args, ["demo-0", "remember.mode", "3"])
        accept(1, 13)
        publish(pro2(1, {
            revision: 13,
            device: Object.assign(pro2(1).device, {pendingEdits: {mode: {value: 3, state: "sent"}}})
        }))
        middleClick()
        compare(commands.length, 2)

        publish(pro2(3, {revision: 14}))
        middleClick()
        compare(commands[2].args, ["demo-0", "remember.mode", "2"])
        accept(2, 15)
        publish(pro2(2, {revision: 15}))
        middleClick()
        compare(commands[3].args, ["demo-0", "remember.mode", "3"])
        accept(3, 16)

        // Custom cycle (15 = all 4) follows button order 1 -> 3 -> 4 -> 2 -> 1.
        const withCycle = (rev, mode, cycle, modes = [1, 2, 3, 4], pendingEdits = {}) => {
            const state = pro2(mode, {revision: rev, modes})
            state.device.settings.cycle = cycle
            state.device.pendingEdits = pendingEdits
            return state
        }
        publish(withCycle(17, 3, 15))
        middleClick()
        compare(commands[4].args, ["demo-0", "remember.mode", "4"])
        accept(4, 18)

        // Skips disallowed Off mode even when included in cycle.
        publish(withCycle(19, 2, 15, [2, 3, 4]))
        middleClick()
        compare(commands[5].args, ["demo-0", "remember.mode", "3"])
        accept(5, 20)

        // Uses a pending cycle edit when choosing the next mode.
        publish(withCycle(21, 3, 6, [2, 3, 4], {cycle: {value: 14, state: "sent"}}))
        middleClick()
        compare(commands[6].args, ["demo-0", "remember.mode", "4"])
        accept(6, 22)

        // Uses a newly applied cycle in Hardware settings even before Wait delivers it.
        publish(withCycle(23, 3, 6, [2, 3, 4]))
        bridge.cycleChoice.select(14)
        accept(7, 24)
        middleClick()
        compare(commands[8].args, ["demo-0", "remember.mode", "4"])
        accept(8, 25)

        // Continues from an unconfirmed mode on screen.
        publish(withCycle(26, 3, 14, [2, 3, 4], {mode: {value: 4, state: "unconfirmed"}}))
        middleClick()
        compare(commands[9].args, ["demo-0", "remember.mode", "2"])
        accept(9, 27)

        // With one AirPod worn and only Transparency available, middle-click does nothing (never mutes).
        publish(withCycle(28, 3, 14, [3]))
        middleClick()
        compare(commands.length, 10)
    }

    function test_middle_click_mutes_models_without_noise_control() {
        publish(basicAirPods({revision: 11, volume: 60, muted: false}))
        middleClick()
        compare(commands.map(c => c.args), [["demo-0", "mute", "1"]])
        compare(mute.Accessible.name, bridge.translate("Unmute"))
        compare(volumeOsd.count, 1)
        compare(Array.from(volumeOsd.signalArguments[0]), [0, "AirPods 2", "audio-volume-muted"])
        // A rejected mute reverts and corrects the OSD back to the unmuted volume.
        reject(0, "Audio output unavailable")
        compare(bridge.lastError, "Audio output unavailable")
        compare(mute.Accessible.name, bridge.translate("Mute"))
        compare(Array.from(volumeOsd.signalArguments[1]), [60, "AirPods 2", "audio-headphones"])

        middleClick()
        accept(1, 12)
        publish(basicAirPods({revision: 12, volume: 60, muted: true}))

        middleClick()
        compare(commands[2].args, ["demo-0", "mute", "0"])
        compare(mute.Accessible.name, bridge.translate("Mute"))
        compare(Array.from(volumeOsd.signalArguments[volumeOsd.count - 1]), [60, "AirPods 2", "audio-headphones"])
        accept(2, 13)

        // Unmuting at 0% volume shows text OSD instead of "Muted".
        publish(basicAirPods({revision: 13, volume: 0, muted: true}))
        middleClick()
        compare(commands[3].args, ["demo-0", "mute", "0"])
        compare(textOsd.count, 1)
        compare(Array.from(textOsd.signalArguments[0]), ["AirPods 2 · 0%", "audio-headphones"])
        accept(3, 14)

        // Legacy service: two consecutive middle-clicks before Wait toggle instead of muting twice.
        publish(basicAirPods({revision: undefined, volume: 60, muted: false}))
        middleClick()
        compare(commands[4].args, ["demo-0", "mute", "1"])
        accept(4, "ok")
        middleClick()
        compare(commands[5].args, ["demo-0", "mute", "0"])
        accept(5, "ok")

        // Unavailable output or missing mute state does nothing.
        publish(basicAirPods({revision: 14, volume: null, muted: false}))
        middleClick()
        publish(basicAirPods({revision: 15, volume: 60, muted: null}))
        middleClick()
        compare(commands.length, 6)
    }

    function test_held_middle_click_cancels_on_external_change_data() {
        return [
            {tag: "pair-switch"},
            {tag: "restart"},
            {tag: "reconnect"},
            {tag: "external-mode"},
            {tag: "cycle-change"},
            {tag: "pending-confirmed"},
            {tag: "model-identified"},
            {tag: "external-mute"},
            {tag: "output-loss"}
        ]
    }
    function test_held_middle_click_cancels_on_external_change(data) {
        const basic = data.tag === "external-mute" || data.tag === "output-loss"
        if (basic) {
            publish(basicAirPods({revision: 11, volume: 50, muted: false}))
        } else if (data.tag === "pending-confirmed") {
            const state = pro2(2, {revision: 11})
            state.device.pendingEdits = {mode: {value: 3, state: "sent"}}
            publish(state)
        } else if (data.tag === "model-identified") {
            publish({
                status: "ready", current: "demo-0", name: "AirPods", revision: 11,
                volume: 50, muted: false, modes: [], savedControls: {},
                device: {settings: {}, pendingEdits: {}}
            })
        } else {
            publish(pro2(data.tag === "cycle-change" ? 3 : 2, {revision: 11}))
        }
        const cx = icon.width / 2
        const cy = icon.height / 2
        mousePress(icon, cx, cy, Qt.MiddleButton)
        if (data.tag === "pair-switch") {
            publish(pro2(2, {revision: 12, current: "demo-1"}))
        } else if (data.tag === "restart") {
            publish(pro2(2, {revision: 1}))
        } else if (data.tag === "reconnect") {
            publish(pro2(2, {revision: 13, sessionRevision: 12}))
        } else if (data.tag === "external-mode") {
            publish(pro2(3, {revision: 12}))
        } else if (data.tag === "cycle-change") {
            const state = pro2(3, {revision: 12})
            state.device.settings.cycle = 14
            publish(state)
        } else if (data.tag === "pending-confirmed") {
            publish(pro2(3, {revision: 12}))
        } else if (data.tag === "model-identified") {
            publish(pro2(2, {revision: 12}))
        } else if (data.tag === "external-mute") {
            publish(basicAirPods({revision: 12, volume: 50, muted: true}))
        } else if (data.tag === "output-loss") {
            publish(basicAirPods({revision: 12, volume: null, muted: false}))
            publish(basicAirPods({revision: 13, volume: 50, muted: false}))
        }
        mouseRelease(icon, cx, cy, Qt.MiddleButton)
        compare(commands.length, 0)
    }
}
