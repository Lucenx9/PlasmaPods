import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

// Only the KDE style that Plasma uses handles the wheel, so tests/qml.sh runs this file with it too.
TestCase {
    id: test
    name: "Wheel"
    when: windowShown
    visible: true
    width: 380
    // Shorter than the controls page with any font.
    height: 250
    property var commands: []

    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args) { test.commands.push(args) }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function report(settings, pendingEdits = {}) {
        const controls = ["cycle", "swipe", "chime", "swipeInterval", "hold", "press", "calls"]
        bridge.state = {status: "ready", current: "demo-0", revision: bridge.revision + 1, cycle_mask: 14,
            pairs: [{id: "demo-0", name: "First", connected: true},
                    {id: "demo-1", name: "Second", connected: false}],
            device: {model: {name: "AirPods Pro 3", number: "A3063", controls}, settings, pendingEdits}}
    }
    function cleanup() { bridge.state = {} }
    function openHardware(name) {
        panel.preferences = true
        findChild(panel, "openHardware").clicked()
        const item = findChild(panel, name)
        tryVerify(() => item.visible && panel.contentHeight > panel.height)
        waitForRendering(panel, 100)
        const top = item.mapToItem(panel.contentItem, 0, 0).y
        panel.contentY = Math.min(top - 100, panel.contentHeight - panel.height)
        verify(panel.contentY > 0)
        return item
    }
    function wheel(item, delta) {
        commands = []
        mouseWheel(item, item.width / 2, item.height / 2, 0, delta)
    }

    function test_scrolling_over_a_picker_moves_the_page_data() {
        return [{tag: "swipeInterval"}, {tag: "hold"}, {tag: "press"}, {tag: "calls"}]
    }
    function test_scrolling_over_a_picker_moves_the_page(data) {
        report({swipeInterval: 2, hold: 1, press: 1, calls: 1})
        const field = openHardware(data.tag)
        const index = field.currentIndex
        const position = panel.contentY
        wheel(field, 120)
        tryVerify(() => panel.contentY < position)
        compare(field.currentIndex, index)
        compare(commands, [])
    }

    function test_scrolling_over_the_pair_name_keeps_the_pair() {
        report({})
        panel.preferences = false
        const field = findChild(panel, "pairPicker")
        tryVerify(() => field.visible)
        waitForRendering(panel, 100)
        wheel(field, -120)
        compare(commands, [])
    }

    function test_scrolling_over_tone_volume_sends_nothing_data() {
        return [{tag: "default", value: 75},
                {tag: "unconfirmed", value: 40, pending: {chime: {value: 40, state: "unconfirmed"}}}]
    }
    function test_scrolling_over_tone_volume_sends_nothing(data) {
        report({}, data.pending)
        const slider = openHardware("chime")
        wheel(slider, -120)
        compare(commands, [])
        compare(slider.value, data.value)
        slider.value = data.value + 1
        compare(commands, [["demo-0", "chime", String(data.value + 1)]])
    }
}
