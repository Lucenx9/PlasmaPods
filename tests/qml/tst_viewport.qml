import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "SettingsViewport"
    when: windowShown
    visible: true
    width: 335
    height: 480

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function test_tab_returns_to_visible_back_button() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        const back = findChild(panel, "preferences")
        const audio = findChild(panel, "openAudio")
        back.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryVerify(() => audio.visible && audio.width > 0)
        audio.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        const restore = findChild(panel, "restore")
        tryVerify(() => restore.visible && panel.contentHeight > panel.height + back.height)
        panel.contentY = panel.contentHeight - panel.height
        restore.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Tab)
        tryVerify(() => back.activeFocus)
        tryVerify(() => back.mapToItem(panel, 0, 0).y >= 0, 1000, "Focused back button is clipped")
    }
}
