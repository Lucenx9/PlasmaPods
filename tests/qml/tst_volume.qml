import QtQuick
import QtQuick.Controls as QQC
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "PairSliders"
    when: windowShown
    width: 402
    height: 640
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function outputSlider(item) {
        if (item instanceof QQC.Slider && item.Accessible.name === bridge.translate("AirPods volume"))
            return item
        for (const child of item.children) {
            const slider = outputSlider(child)
            if (slider) return slider
        }
        return null
    }

    function test_switch_during_drag_data() {
        return [{tag: "volume"}, {tag: "noiseAllowed"}]
    }

    function test_switch_during_drag(data) {
        tryVerify(() => bridge.ready && bridge.current === "demo-0")
        verify(bridge.state.demo)
        const slider = data.tag === "volume" ? outputSlider(panel) : findChild(panel, data.tag)
        tryCompare(slider, "visible", true)
        waitForRendering(slider, 200)
        const original = bridge.state
        const expected = slider.value
        const y = slider.height / 2
        try {
            mousePress(slider, slider.width * 0.6, y)
            mouseMove(slider, slider.width * 0.7, y)
            verify(slider.pressed)
            // Model a second pair with identical controls and values, including Adaptive.
            bridge.state = Object.assign({}, original, {current: "demo-1"})
            const serial = bridge.commandId
            mouseMove(slider, slider.width * 0.2, y)
            mouseRelease(slider, slider.width * 0.2, y)
            compare(bridge.commandId, serial)
            compare(slider.value, expected)
        } finally {
            bridge.state = original
        }
    }
}
