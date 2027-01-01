import QtQuick
import QtTest
import QtQuick.Templates as T
import "../../plasmoid/contents/ui" as Pods

// Sweeps every control on every page, so a new one is covered without its own test.
TestCase {
    id: test
    name: "Controls"
    when: windowShown
    visible: true
    width: 402
    // Tall enough to press every control without scrolling.
    height: 1800
    property var commands: []
    property bool answer: true

    Pods.Bridge { id: demo }
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            if (method === "UpdateStatus") return callback({value: JSON.stringify({method: "user", update: {status: "idle"}})})
            test.commands.push(args)
            // A rejection restores the reported value, so one control cannot affect the next.
            if (test.answer) callback({isError: true, error: {message: "Service busy"}})
        }
    }
    // Qt Quick Test cannot mark a key event as a repeat.
    property bool repeating: false
    Pods.Panel {
        id: panel
        api: bridge
        anchors.fill: parent
        function isRepeat(event) { return test.repeating }
    }
    SignalSpy { id: clicks; signalName: "clicked" }
    // Stands for another widget on the same desktop.
    T.Button { id: neighbour }
    Pods.Preferences { id: index; api: bridge; visible: false }

    function initTestCase() { tryCompare(demo, "ready", true) }
    function cleanup() {
        answer = true
        repeating = false
        clicks.target = null
        bridge.state = {}
        panel.preferences = false
    }

    function views() {
        const rows = ["", "Settings", ...index.pages.map(page => page[0])].map(page => ["full", page])
        return rows.concat([["demo", "Audio"], ["chooser", "Audio"], ["advanced", "Audio"], ["recording", ""], ["offline", ""]])
            .map(([variant, page]) => ({tag: variant + " " + (page || "Panel"), variant, page}))
    }

    // The demo snapshot decides what exists. The other variants reveal controls it keeps hidden.
    function snapshot(variant, revision) {
        const state = JSON.parse(JSON.stringify(demo.state))
        state.revision = revision
        if (variant === "demo") return state
        if (variant === "recording") return Object.assign(state, {hdMic: "active"})
        const id = state.current
        state.keyRemovals = {[id]: "failed"}
        state.nearby_ids = [id]
        if (variant === "offline") return Object.assign(state, {status: "offline", device: null})
        const settings = {mode: 2, level: 40, conversation: 1}
        Object.assign(state, {
            proximity: true, duckMode: 2,
            rememberedHD: "stereo", hdMic: "failed", hdMicError: "noAudio",
            hdMicDefault: variant === "chooser",
            history_enabled: true, history: {samples: [{at: 1700000000, levels: [81, 92, 63]}]},
            profiles: state.profiles.map(() => ({settings, app: "org.example.Player"}))
        })
        state.device.model.controls.push("optimized", "crown")
        if (variant === "chooser") Object.assign(state, {rememberedHD: null, hdMicOfferStandby: true, hdMicKeepOn: false})
        Object.assign(state.device.settings, {optimized: 1, crown: 0})
        return state
    }

    function controls(parent = panel) {
        const found = []
        for (const child of parent.children) {
            if (!child.visible) continue
            if ([T.AbstractButton, T.ComboBox, T.Slider, TextInput, TextEdit].some(type => child instanceof type))
                found.push(child)
            else found.push(...controls(child))
        }
        return found
    }
    function label(item) { return item.Accessible.name || (item instanceof T.AbstractButton ? item.text : "") }
    function describe(item) { return item.objectName + " \"" + label(item) + "\"" }

    function menu(item) { return Array.from(item.resources).find(child => child instanceof T.Menu) }
    function open(view) {
        bridge.state = {}
        panel.preferences = false
        bridge.state = snapshot(view.variant, 5)
        if (view.page) panel.preferences = true
        const page = view.page === "Settings" ? "" : view.page
        const entry = findChild(panel, "open" + (page || "Audio"))
        if (page) {
            verify(entry.visible, "No entry for the page")
            entry.clicked()
        }
        const choosing = view.variant === "chooser" || view.variant === "advanced"
        if (choosing) findChild(panel, "hdMic").clicked()
        if (view.variant === "advanced") findChild(panel, "advancedHD").clicked()
        // Positions settle on polish. Rendering each frame would take most of the run.
        while (isPolishScheduled(panel.Window.window)) waitForPolish(panel.Window.window, 1000)
        let settings = entry
        while (!settings.pages) settings = settings.parent
        compare(settings.visible, !!view.page)
        compare(settings.page, page)
        compare(findChild(panel, "rememberHD").visible, choosing)
        compare(findChild(panel, "standbyHD").visible, view.variant === "chooser")
        compare(findChild(panel, "hdMicDefault").visible, choosing)
        compare(findChild(panel, "hdMicDictation").visible, view.variant === "advanced")
        const items = controls()
        verify(items.some(item => item.objectName !== "preferences"), "The page has no controls of its own")
        return items
    }
    // The replacement service reports the same pair from a lower revision.
    function restart(view) { bridge.state = snapshot(view.variant, 1) }
    function each(view, items, use) {
        for (let i = 0; i < items.length; i++) {
            // Drop what the previous control left behind. It can also open another page or rebuild this one.
            restart(view)
            bridge.state = snapshot(view.variant, 5)
            let now = controls()
            if (now.length !== items.length || now.some((item, k) => item !== items[k])) now = open(view)
            const item = now[i]
            commands = []
            // These wait for a draft. Any other disabled control would go unchecked.
            const draft = ["applyCycle", "saveRule", "rename"].includes(item.objectName)
            verify(item.enabled || draft, "Disabled: " + describe(item))
            if (!item.enabled || item instanceof TextInput || item instanceof TextEdit) continue
            use(item, describe(item))
            // An open popup would cover the next control.
            const popup = item.popup ?? menu(item)
            if (popup) {
                popup.close()
                tryCompare(popup, "visible", false, 1000)
            }
        }
    }

    function isToggle(item) {
        return [Accessible.CheckBox, Accessible.RadioButton].includes(item.Accessible.role) ||
            item instanceof T.CheckBox || item instanceof T.RadioButton || item instanceof T.Switch
    }

    function confirmation(item) {
        if (item.objectName === "forgetPair") return findChild(item.parent, "confirmForget")
        if (["history", "clearHistory"].includes(item.objectName)) return findChild(panel, "confirmHistory")
        return null
    }

    function confirmAction(item) {
        const dialog = confirmation(item)
        compare(commands, [])
        tryCompare(dialog, "opened", true)
        findChild(dialog, item.objectName === "forgetPair" ? "eraseData" : "eraseHistory").accessiblePressAction()
        tryCompare(dialog, "visible", false)
    }

    // Navigation and draft edits don't send a command until another action confirms a choice.
    function localAction(item, view) {
        const key = item.objectName
        return item instanceof T.ItemDelegate || item.Accessible.role === Accessible.ButtonMenu ||
            (view.page === "Profiles" && item instanceof T.ComboBox) || /^cycle\d$/.test(key) ||
            ["preferences", "offlineUpdates", "rememberHD", "standbyHD", "advancedHD"].includes(key) ||
            (key === "hdMic" && !bridge.micEnabled)
    }

    function test_turn_off_hd_only_in_audio_settings() {
        const stop = findChild(panel, "stopMic")
        const turnsOffHD = item => label(item) === stop.Accessible.name
        for (const variant of ["demo", "recording"]) {
            verify(!open({variant, page: "Settings"}).some(turnsOffHD), variant)
            compare(open({variant, page: "Audio"}).filter(turnsOffHD).length, 1, variant)
        }
    }

    function test_actions_data() { return views() }
    function test_actions(view) {
        const items = open(view)
        // Check names before the action sweep skips disabled controls and text inputs.
        for (const item of items) {
            verify(label(item), "No accessible name: " + describe(item))
            // The current choice says nothing about the setting.
            if (item instanceof T.ComboBox) verify(label(item) !== item.displayText, "Name the setting: " + describe(item))
        }
        // Without a reply, the control keeps showing the new choice.
        answer = false
        each(view, items, (item, name) => {
            const sent = localAction(item, view) ? 0 : 1
            if (item instanceof T.ComboBox) {
                item.Accessible.pressAction()
                tryCompare(item.popup, "opened", true, 1000, name)
                const content = item.popup.contentItem
                const list = content instanceof ListView ? content : content.contentItem
                const other = (item.currentIndex + 1) % item.count
                tryVerify(() => !!list.itemAtIndex(other), 1000, name)
                const text = item.displayText
                list.itemAtIndex(other).Accessible.pressAction()
                verify(item.displayText !== text, name)
                tryCompare(item.popup, "visible", false, 1000)
            } else if (item instanceof T.Slider) {
                const reported = item.value
                item.Accessible.increaseAction()
                compare(item.value, reported + 1, name)
                item.Accessible.decreaseAction()
                compare(item.value, reported, name)
                compare(commands.length, 2, name)
                return
            } else if (isToggle(item)) {
                const checked = item.checked
                item.Accessible.toggleAction()
                if (item.objectName === "history" && checked) {
                    compare(item.checked, true)
                    confirmAction(item)
                }
                compare(item.checked, item.Accessible.role === Accessible.RadioButton || !checked, name)
            } else if (item.Accessible.role === Accessible.ButtonMenu) {
                item.Accessible.pressAction()
                tryCompare(menu(item), "opened", true, 1000, name)
            } else if (!(item instanceof T.Button)) {
                item.Accessible.pressAction()
                verify(!item.visible, name)
            } else {
                const key = item.objectName
                // Plain Qt buttons provide the native action. The HD buttons also expose QML handlers.
                if (["hdMic", "advancedHD", "enableHD", "stopMic"].includes(key))
                    item.Accessible.pressAction()
                else item.accessiblePressAction()
                if (key === "forgetPair" || key === "clearHistory") {
                    confirmAction(item)
                } else if (key === "preferences") {
                    compare(findChild(panel, "openAudio").visible, view.page !== "Settings", name)
                } else if (key === "offlineUpdates") {
                    verify(findChild(panel, "checkUpdates").visible, name)
                } else if (key === "advancedHD") {
                    compare(findChild(panel, "hdMicDictation").visible, view.variant === "chooser", name)
                } else if (key === "hdMic" && !bridge.micEnabled) {
                    compare(findChild(panel, "enableHD").visible, view.variant === "full", name)
                }
            }
            compare(commands.length, sent, name)
        })
    }

    function repeatSpace() {
        repeating = true
        for (let i = 0; i < 3; i++) {
            keyRelease(Qt.Key_Space)
            keyPress(Qt.Key_Space)
        }
        repeating = false
    }
    function test_held_space_clicks_once_data() { return views() }
    function test_held_space_clicks_once(view) {
        each(view, open(view), (item, name) => {
            if (!(item instanceof T.AbstractButton)) return
            clicks.target = item
            clicks.clear()
            item.forceActiveFocus()
            keyPress(Qt.Key_Space)
            repeatSpace()
            compare(clicks.count, 0, name)
            verify(item.pressed, name)
            keyRelease(Qt.Key_Space)
            compare(clicks.count, 1, name)
        })
    }
    function test_other_widgets_keep_their_repeats() {
        clicks.target = neighbour
        clicks.clear()
        neighbour.forceActiveFocus()
        keyPress(Qt.Key_Space)
        repeatSpace()
        keyRelease(Qt.Key_Space)
        compare(clicks.count, 4)
    }

    function test_held_space_ignores_a_new_focus() {
        open({variant: "full", page: "Updates"})
        commands = []
        const button = findChild(panel, "checkUpdates")
        findChild(panel, "preferences").forceActiveFocus()
        keyPress(Qt.Key_Space)
        button.forceActiveFocus()
        repeatSpace()
        keyRelease(Qt.Key_Space)
        compare(commands, [])
        verify(panel.preferences)
    }

    function test_held_tab_keeps_moving() {
        open({variant: "full", page: "Settings"})
        const first = findChild(panel, "openAudio")
        first.forceActiveFocus()
        repeating = true
        keyPress(Qt.Key_Tab)
        repeating = false
        keyRelease(Qt.Key_Tab)
        verify(!first.activeFocus)
    }

    function test_restart_cancels_a_held_control_data() { return views() }
    function test_restart_cancels_a_held_control(view) {
        each(view, open(view), (item, name) => {
            const checked = item.checked
            // Move a slider away from its value, or releasing it would never send anything.
            const x = item.width * (item instanceof T.Slider ? (item.value > 50 ? 0.2 : 0.8) : 0.5)
            mousePress(item, x)
            verify(item.pressed, "Not pressed: " + name)
            restart(view)
            mouseRelease(item, x)
            compare(commands, [], name)
            const dialog = confirmation(item)
            if (dialog) verify(!dialog.visible, name)
            // The cycle's boxes edit a draft without sending it.
            compare(item.checked, checked, name)
        })
    }

    // Compare the whole page: a request can lock or change other controls too.
    function shown() {
        return controls().map(item => [describe(item), item.enabled, item.checked, item.value, item.currentIndex].join(" "))
    }
    function test_restart_drops_unanswered_choices_data() { return views() }
    function test_restart_drops_unanswered_choices(view) {
        answer = false
        const items = open(view)
        restart(view)
        const expected = shown()
        each(view, items, (item, name) => {
            if (item instanceof T.ComboBox) item.activated((item.currentIndex + 1) % item.count)
            else if (item instanceof T.Slider) item.Accessible.increaseAction()
            else item.clicked()
            const dialog = confirmation(item)
            if (dialog) {
                compare(commands, [], name)
                tryCompare(dialog, "opened", true)
                restart(view)
                tryCompare(dialog, "visible", false)
                compare(commands, [], name)
                return
            }
            if (localAction(item, view)) {
                compare(commands, [], name)
                return
            }
            compare(commands.length, 1, name)
            restart(view)
            compare(shown(), expected, name)
        })
    }
}
