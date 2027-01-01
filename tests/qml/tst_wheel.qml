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
        const controls = ["mode", "level", "cycle", "swipe", "chime", "swipeInterval", "hold", "press", "calls"]
        bridge.state = {status: "ready", current: "demo-0", revision: bridge.revision + 1, cycle_mask: 14, volume: 52,
            pairs: [{id: "demo-0", name: "First", connected: true},
                    {id: "demo-1", name: "Second", connected: false}],
            device: {model: {name: "AirPods Pro 3", number: "A3063", controls}, settings, pendingEdits}}
    }
    function cleanup() { bridge.state = {} }
    function openHardware(name) {
        panel.preferences = true
        findChild(panel, "openHardware").clicked()
        return scrollTo(name)
    }
    function scrollTo(name) {
        const item = findChild(panel, name)
        tryVerify(() => item.visible && panel.contentHeight > panel.height)
        waitForRendering(panel, 100)
        const top = item.mapToItem(panel.contentItem, 0, 0).y
        panel.contentY = Math.min(top - 100, panel.contentHeight - panel.height)
        verify(panel.contentY > 0)
        verify(top >= panel.contentY && top + item.height <= panel.contentY + panel.contentItem.parent.height)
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

    function test_scrolling_over_a_slider_moves_the_page_data() {
        return [{tag: "volume", value: 52}, {tag: "noiseAllowed", value: 39},
                {tag: "default", value: 80},
                {tag: "unconfirmed", value: 40, pending: {chime: {value: 40, state: "unconfirmed"}}}]
    }
    function test_scrolling_over_a_slider_moves_the_page(data) {
        report({mode: 4, level: 39}, data.pending)
        panel.preferences = false
        const tone = data.tag === "default" || data.tag === "unconfirmed"
        const slider = tone ? openHardware("chime") : scrollTo(data.tag)
        const position = panel.contentY
        wheel(slider, 120)
        tryVerify(() => panel.contentY < position)
        tryCompare(panel, "moving", false)
        compare(commands, [])
        compare(slider.value, data.value)
        slider.value = data.value + 0.1
        compare(commands, [])
        compare(slider.value, data.value)
        if (tone) {
            slider.value = data.value + 1
            compare(commands, [["demo-0", "chime", String(data.value + 1)]])
            mouseClick(slider, slider.width - 1, slider.height / 2)
            compare(commands[1], ["demo-0", "chime", "100"])
        }
    }
}
