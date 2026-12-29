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
        const basic = {name: "AirPods 2", number: "A2031", recording: false, controls: ["microphone"]}
        const max = {name: "AirPods Max 1", number: "A2096", controls: ["mode", "press"]}
        return [
            {tag: "preferences", after: {status: "offline"}},
            {tag: "pairPicker", key: Qt.Key_Down, after: {status: "offline"}},
            {tag: "stopMic", before: {hdMic: "active"}, after: {hdMic: "off"}},
            {tag: "conversation", before: {revision: 42},
                after: {current: "two", device: {model: max, headphones: true, settings: {}, levels: [], charging: []}}, menu: true},
            {tag: "noiseAllowed", key: Qt.Key_Right,
                before: {device: {model: {name: "AirPods", number: "A3048", controls: ["mode", "level"]},
                    settings: {mode: 4, level: 40}, levels: [], charging: []}},
                after: {device: {model: {name: "AirPods", number: "A3048", controls: ["mode", "level"]},
                    settings: {mode: 3, level: 40}, levels: [], charging: []}}},
            {tag: "openProfiles", preferences: true,
                after: {current: "two", device: {model: basic, settings: {}, levels: [], charging: []}}},
            {tag: "openHardware", preferences: true,
                after: {current: "two", device: {model: basic, settings: {}, levels: [], charging: []}}},
            {tag: "openNearby", preferences: true,
                after: {current: "two", device: {model: max, headphones: true, settings: {}, levels: [], charging: []}}},
            ...["swipeInterval", "hold", "press", "calls"].map(tag => ({
                tag, page: "Hardware", key: Qt.Key_Down, before: {revision: 42},
                after: {revision: 1, device: {model: null, settings: {}, levels: [], charging: []}}
            })),
            {tag: "chime", page: "Hardware", key: Qt.Key_Right, before: {revision: 42},
                after: {revision: 1, device: {model: null, settings: {}, levels: [], charging: []}}},
            {tag: "forgetHD", page: "Audio", before: {rememberedHD: "plain", hdMic: "off"}, after: {hdMic: "ready"}},
            {tag: "hdMic", page: "Audio", before: {hdMic: "failed", hdMicError: "noAudio"}, after: {hdMic: null, device: {model: basic}}},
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
            {tag: "connectPair", offline: true, after: {status: "sync"}},
            {tag: "languagePicker", offline: true, key: Qt.Key_Down, after: {status: "sync"}},
            {tag: "reconnect", offline: true, before: {pairs:[]}, after: {status: "sync"}},
            {tag: "pairOptions", offline: true, after: {current: "two"}}
        ]
    }

    function test_hidden_action(data) {
        const model = {name: "AirPods", number: "A3048", controls: [
            "conversation", "stem", "mode", "level", "microphone", "one", "allowOff", "personal",
            "swipeInterval", "hold", "press", "calls", "chime"
        ]}
        const original = Object.assign({
            current: "one", status: data.offline ? "offline" : "ready",
            pairs: [{id: "one", name: "A"}, {id: "two", name: "B"}],
            device: {model, settings: {}, levels: [], charging: []}
        }, data.before)
        bridge.state = original
        panel.preferences = !!(data.page || data.preferences)
        if (data.page) findChild(panel, "open" + data.page).clicked()
        const root = data.offline ? findChild(panel, "offlinePage") : panel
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
        compare(panel.preferences, !!(data.page || data.preferences))
        if (data.preferences) verify(findChild(panel, "openAudio").visible, "A hidden entry opened its settings page")
        if (data.tag === "pairOptions") verify(!findChild(action, "pairMenu").visible)
        verify(!action.activeFocus)
        bridge.state = original
        const restored = findChild(root, data.control ?? data.tag)
        verify(restored.visible && restored.enabled)
    }
}
