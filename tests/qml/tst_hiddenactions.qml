import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "HiddenActions"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent; preferences: true }

    function cleanup() {
        if (bridge.state.demo && bridge.current === "demo-1") {
            bridge.send("select", "demo-0")
            tryCompare(bridge, "current", "demo-0")
        }
    }

    function test_switch_pair_data() {
        return [{tag: "toggle", name: "resume"}, {tag: "menu", name: "micPicker"}]
    }

    function test_switch_pair(data) {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        tryCompare(bridge, "current", "demo-0")
        const audio = findChild(panel, "openAudio")
        tryVerify(() => audio.visible && audio.width > 0)
        audio.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        const control = findChild(panel, data.name)
        const menu = findChild(panel, "micOptions")
        tryVerify(() => control.visible && control.enabled)
        control.forceActiveFocus(Qt.TabFocusReason)
        if (data.name === "micPicker") {
            keyClick(Qt.Key_Space)
            tryCompare(menu, "opened", true)
        }
        bridge.send("select", "demo-1")
        tryVerify(() => bridge.headphones && audio.visible && !control.visible && !menu.visible)
        waitForRendering(panel, 250)
        const commands = bridge.commandId
        keyClick(Qt.Key_Space)
        compare(bridge.commandId, commands, "A hidden setting sent a command to the new pair")
        verify(!menu.visible, "The hidden microphone menu reopened")
        verify(!control.activeFocus)
    }
}
