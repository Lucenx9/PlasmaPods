import QtQuick
import QtTest
import QtQuick.Controls as QQC
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "SliderKeys"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function sliderFor(item, label) {
        if (item instanceof QQC.Slider && item.Accessible.name === label) return item
        for (const child of item.children) {
            const found = sliderFor(child, label)
            if (found) return found
        }
        return null
    }

    function test_arrow_steps_data() {
        return [
            {tag: "volume", label: "AirPods volume", up: Qt.Key_Right, down: Qt.Key_Left},
            {tag: "level", label: "Ambient noise allowed", up: Qt.Key_Right, down: Qt.Key_Left},
            // Plasma mirrors the popup in right-to-left languages.
            {tag: "volume mirrored", label: "AirPods volume", up: Qt.Key_Left, down: Qt.Key_Right}
        ]
    }

    function test_arrow_steps(data) {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        const slider = sliderFor(panel, bridge.translate(data.label))
        tryCompare(slider, "visible", true)
        slider.LayoutMirroring.enabled = data.up === Qt.Key_Left
        const reported = () => data.tag.startsWith("volume") ? bridge.state.volume : 100 - bridge.settings.level
        const original = reported()
        verify(original > 0 && original < 100)
        compare(slider.value, original)
        slider.forceActiveFocus(Qt.TabFocusReason)
        const steps = [[() => keyClick(data.up), () => keyClick(data.down)],
                       [slider.Accessible.increaseAction, slider.Accessible.decreaseAction]]
        for (const [up, down] of steps) {
            up()
            tryVerify(() => reported() === original + 1, 1000, "One step should change the confirmed value")
            tryCompare(slider, "value", original + 1)
            down()
            tryCompare(slider, "value", original)
            tryVerify(() => reported() === original)
        }
    }
}
