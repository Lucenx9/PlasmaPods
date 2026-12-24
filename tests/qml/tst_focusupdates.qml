import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "FocusUpdates"
    when: windowShown
    width: 402
    height: 562
    visible: true
    property var commands: []
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            callback({isError: false})
        }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function cleanup() {
        panel.preferences = false
        bridge.state = {}
        commands = []
    }

    function test_hidden_action_data() {
        return [
            {tag: "preferences", after: {status: "offline"}},
            {tag: "pairPicker", key: Qt.Key_Down, after: {status: "offline"}},
            {tag: "stopMic", before: {hdMic: "active"}, after: {hdMic: "off"}},
            {tag: "forgetHD", page: "Audio", before: {rememberedHD: "plain", hdMic: "off"}, after: {hdMic: "ready"}},
            {tag: "retryHD", page: "Audio", before: {hdMic: "failed", hdMicError: "noAudio"}, after: {hdMic: "opening"}},
            {tag: "pauseLast", page: "Audio", before: {pause: true}, after: {pause: false}},
            {tag: "duck", page: "Audio", key: Qt.Key_Down, before: {duckMode: 1}, after: {duckMode: 2}},
            {tag: "duckMode", page: "Audio", key: Qt.Key_Down, before: {revision: 42, duckMode: 0},
                after: {revision: 1, device: {model: null}}},
            {tag: "stem", page: "Audio", before: {revision: 42}, after: {revision: 1, device: {model: null}}},
            {tag: "restore", page: "Audio", before: {restore: true}, after: {device: {model: null}}},
            ...["one", "allowOff", "personal", "micPicker"].map(tag => ({
                tag, page: "Audio", before: {revision: 42, hdMic: "off"},
                after: {revision: 1, device: {model: null}}, menu: true
            })),
            {tag: "personal reading", control: "personal", page: "Audio", before: {revision: 42},
                after: {revision: 1, device: {model: null, settings: {personal: 1}}}},
            {tag: "clearHistory", page: "History", before: {history: {unavailable: true}}, after: {history: {}}},
            {tag: "serialToggle", page: "Diagnostics", after: {device: {model: null}}},
            {tag: "nameEditor", page: "Diagnostics", key: Qt.Key_Return, before: {revision: 42},
                after: {revision: 1, device: {model: null}}},
            {tag: "retryKeys", page: "Diagnostics", before: {keyRemovals: {one: "failed"}},
                after: {keyRemovals: {one: "pending"}}},
            {tag: "offlinePicker", offline: true, key: Qt.Key_Down, after: {status: "sync"}},
            {tag: "languagePicker", offline: true, key: Qt.Key_Down, after: {status: "sync"}},
            {tag: "reconnect", offline: true, after: {status: "sync"}},
            {tag: "forgetPair", offline: true, after: {current: "two"}}
        ]
    }

    function test_hidden_action(data) {
        const model = {name: "AirPods", number: "A3048", controls: ["conversation", "stem", "mode", "microphone", "one", "allowOff", "personal"]}
        const original = Object.assign({
            current: "one", status: data.offline ? "offline" : "ready",
            pairs: [{id: "one", name: "A"}, {id: "two", name: "B"}],
            device: {model, settings: {}, levels: [], charging: []}
        }, data.before)
        bridge.state = original
        panel.preferences = !!data.page
        if (data.page) findChild(panel, "open" + data.page).clicked()
        const root = data.offline ? findChild(panel, "offlinePicker").parent : panel
        const action = findChild(root, data.control ?? data.tag)
        verify(action.visible && action.enabled)
        action.forceActiveFocus(Qt.TabFocusReason)
        verify(action.activeFocus)
        bridge.state = Object.assign({}, original, data.after)
        verify(!action.visible)
        if (data.tag === "nameEditor") keyClick(Qt.Key_X)
        keyClick(data.key ?? Qt.Key_Space)
        if (data.menu) {
            const menu = data.tag === "micPicker" ? findChild(root, "micOptions") : findChild(action, "toggleOptions")
            verify(!menu.visible)
        }
        compare(commands.length, 0)
        compare(panel.preferences, !!data.page)
        if (data.tag === "forgetPair") verify(!findChild(action.parent, "confirmForget").visible)
        verify(!action.activeFocus)
        bridge.state = original
        verify(action.visible && action.enabled)
    }
}
