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
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    Pods.Preferences { id: index; api: bridge; visible: false }
    SignalSpy { id: clicks; signalName: "clicked" }

    function initTestCase() { tryCompare(demo, "ready", true) }
    function cleanup() { answer = true; bridge.state = {}; panel.preferences = false }

    function views() {
        const rows = ["", "Settings", ...index.pages.map(page => page[0])].map(page => ["full", page])
        return rows.concat([["demo", "Audio"], ["chooser", "Audio"], ["offline", ""]])
            .map(([variant, page]) => ({tag: variant + " " + (page || "Panel"), variant, page}))
    }

    // The demo snapshot decides what exists. The other variants reveal controls it keeps hidden.
    function snapshot(variant, revision) {
        const state = JSON.parse(JSON.stringify(demo.state))
        state.revision = revision
        if (variant === "demo") return state
        const id = state.current
        state.keyRemovals = {[id]: "failed"}
        state.nearby_ids = [id]
        if (variant === "offline") return Object.assign(state, {status: "offline", device: null})
        const settings = {mode: 2, level: 40, personal: 0, conversation: 1}
        Object.assign(state, {
            canRefreshOne: true, proximity: true, duckMode: 2, rememberedHD: 2, hdMic: "failed", hdMicError: "noAudio",
            history_enabled: true, history: {samples: [{at: 1700000000, levels: [81, 92, 63]}]},
            profiles: state.profiles.map(() => ({settings, app: "org.example.Player"}))
        })
        state.device.model.controls.push("optimized", "crown")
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
    function describe(item) { return (item.objectName || item.toString()) + " \"" + label(item) + "\"" }

    function open(view) {
        bridge.state = {}
        panel.preferences = false
        bridge.state = snapshot(view.variant, 5)
        if (view.page) panel.preferences = true
        if (view.page && view.page !== "Settings") findChild(panel, "open" + view.page).clicked()
        if (view.variant === "chooser") findChild(panel, "retryHD").clicked()
        // Positions settle on polish. Rendering each frame would take most of the run.
        while (isPolishScheduled(panel.Window.window)) waitForPolish(panel.Window.window, 1000)
    }
    function each(view, use) {
        open(view)
        const items = controls()
        verify(items.length > 0, "No controls found")
        for (let i = 0; i < items.length; i++) {
            // The previous control can open another page or rebuild this one.
            const now = controls()
            if (now.length === items.length && now.every((item, k) => item === items[k]))
                bridge.state = snapshot(view.variant, 5)
            else open(view)
            const item = controls()[i]
            commands = []
            if (item.enabled && !(item instanceof TextInput || item instanceof TextEdit)) use(item, describe(item))
        }
    }

    function isToggle(item) {
        return [Accessible.CheckBox, Accessible.RadioButton].includes(item.Accessible.role) ||
            item instanceof T.CheckBox || item instanceof T.RadioButton || item instanceof T.Switch
    }

    function test_names_data() { return views() }
    function test_names(view) {
        open(view)
        for (const item of controls()) {
            verify(label(item), "No accessible name: " + describe(item))
            // Qt would use the current value as the name, which hides the setting.
            if (!(item instanceof T.AbstractButton)) verify(item.Accessible.name, "Name the setting: " + describe(item))
        }
    }

    function test_actions_data() { return views() }
    function test_actions(view) {
        each(view, (item, name) => {
            if (item instanceof T.ComboBox) {
                item.Accessible.pressAction()
                tryCompare(item.popup, "opened", true, 1000, name)
                item.popup.close()
                tryCompare(item.popup, "visible", false, 1000)
            } else if (item instanceof T.Slider) {
                item.Accessible.increaseAction()
                item.Accessible.decreaseAction()
                compare(commands.length, 2, name)
            } else {
                // Qt itself presses a plain Button. Other types and roles need a handler.
                if (item instanceof T.Button && [Accessible.NoRole, Accessible.Button].includes(item.Accessible.role)) return
                clicks.target = item
                clicks.clear()
                if (isToggle(item)) item.Accessible.toggleAction()
                else item.Accessible.pressAction()
                compare(clicks.count, 1, name)
            }
        })
    }

    function test_restart_cancels_a_held_control_data() { return views() }
    function test_restart_cancels_a_held_control(view) {
        each(view, (item, name) => {
            mousePress(item)
            verify(item.pressed, "Not pressed: " + name)
            // The replacement service reports the same pair from a lower revision.
            bridge.state = snapshot(view.variant, 1)
            mouseRelease(item)
            compare(commands, [], name)
            if (item instanceof T.ComboBox) item.popup.close()
        })
    }

    function test_restart_drops_unanswered_choices_data() { return views() }
    function test_restart_drops_unanswered_choices(view) {
        answer = false
        each(view, (item, name) => {
            const property = item instanceof T.ComboBox ? "currentIndex" : item instanceof T.Slider ? "value"
                : isToggle(item) ? "checked" : ""
            if (!property) return
            const reported = item[property]
            if (item instanceof T.ComboBox) item.activated((reported + 1) % item.count)
            else if (item instanceof T.Slider) item.Accessible.increaseAction()
            else item.Accessible.toggleAction()
            if (!commands.length) return
            bridge.state = snapshot(view.variant, 1)
            compare(item[property], reported, name)
        })
    }
}
