import QtQuick
import QtTest
import QtQuick.Controls as QQC
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "MainFocus"
    when: windowShown
    width: 335
    height: 345
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function checkFocus(item, name) {
        tryVerify(() => item.visualFocus && item.visible, 500, "Expected focus on " + name)
        tryVerify(() => {
            const y = item.mapToItem(panel, 0, 0).y
            return y >= 0 && y + item.height <= panel.height
        }, 500, name + " is outside the viewport")
    }

    function test_volume_and_wrap_to_picker() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        const pause = findChild(panel, "pause")
        tryVerify(() => pause.visible && panel.contentHeight > height)
        pause.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Tab)
        checkFocus(findChild(panel, "setDefaultOutput"), "setDefaultOutput")
        keyClick(Qt.Key_Tab)
        checkFocus(findChild(panel, "mute"), "mute")
        keyClick(Qt.Key_Tab)
        const volume = panel.Window.activeFocusItem
        verify(volume instanceof QQC.Slider)
        checkFocus(volume, "volume")
        keyClick(Qt.Key_Tab)
        checkFocus(findChild(panel, "pairPicker"), "pairPicker")
        keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
        checkFocus(volume, "volume")
    }
}
