import QtQuick
import QtQuick.Controls as QQC
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "IconTips"
    when: windowShown
    width: 335
    height: 562
    visible: true

    Pods.Bridge {
        id: bridge
        function watch() {}
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function init() {
        bridge.state = {status: "ready", current: "demo-0", volume: 60, muted: false,
                        device: {model: {name: "Buds", number: "A3048", controls: ["mode"]}},
                        profiles: [{settings: {mode: 2}}]}
        verify(waitForPolish(panel))
    }

    function cleanup() {
        mouseMove(panel, 1, 1)
        bridge.state = {}
    }

    function test_settings_follow_keyboard_navigation() {
        const button = findChild(panel, "preferences")
        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(button.QQC.ToolTip, "visible", true)
        compare(button.QQC.ToolTip.toolTip.text, bridge.translate("Back"))
        keyClick(Qt.Key_Space)
        tryCompare(button.QQC.ToolTip.toolTip, "text", bridge.translate("AirPods Settings"))
        keyClick(Qt.Key_Tab)
        tryCompare(button.QQC.ToolTip, "visible", false)
    }

    function test_mute_follows_output_under_pointer() {
        const button = findChild(panel, "mute")
        waitForRendering(panel, 250)
        // Qt disables hover effects on the offscreen platform.
        button.hoverEnabled = true
        mouseMove(button, button.width / 2, button.height / 2)
        tryCompare(button.QQC.ToolTip, "visible", true)
        compare(button.QQC.ToolTip.toolTip.text, bridge.translate("Mute"))
        bridge.state = Object.assign({}, bridge.state, {muted: true})
        tryCompare(button.QQC.ToolTip.toolTip, "text", bridge.translate("Unmute"))
        bridge.state = Object.assign({}, bridge.state, {volume: null})
        tryCompare(button.QQC.ToolTip, "visible", false)
    }

    function test_delete_profile() {
        panel.preferences = true
        findChild(panel, "openProfiles").clicked()
        const button = findChild(panel, "deleteProfile")
        button.forceActiveFocus(Qt.TabFocusReason)
        tryCompare(button.QQC.ToolTip, "visible", true)
        compare(button.QQC.ToolTip.toolTip.text, bridge.translate("Delete profile"))
        panel.preferences = false
        tryCompare(button.QQC.ToolTip, "visible", false)
    }
}
