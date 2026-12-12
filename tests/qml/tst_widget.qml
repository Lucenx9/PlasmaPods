import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "PlasmaPods"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function test_buttons() {
        tryCompare(bridge, "ready", true)
        mouseClick(findChild(panel, "preferences"))
        tryCompare(panel, "preferences", true)
        mouseClick(findChild(panel, "preferences"))
        mouseClick(findChild(panel, "mode2"))
        tryVerify(() => bridge.settings.mode === 2)
        mouseClick(findChild(panel, "pause"))
        tryVerify(() => !bridge.state.pause)
    }
    function test_commands() {
        tryCompare(bridge, "ready", true, 4000)
        compare(bridge.state.device.levels[0], 86)
        bridge.send("mode", 3)
        tryVerify(() => bridge.settings.mode === 3)
        bridge.send("mode", 4)
        tryVerify(() => bridge.settings.mode === 4)
    }
}
