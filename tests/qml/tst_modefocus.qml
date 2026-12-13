import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "ModeFocus"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function test_selected_mode_shows_keyboard_focus() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        const mode = findChild(panel, "mode4")
        tryCompare(mode, "selected", true)
        const previous = findChild(panel, "mode3")
        mouseMove(panel, 1, 1)
        previous.forceActiveFocus(Qt.TabFocusReason)
        waitForRendering(panel, 250)
        const edge = mode.mapToItem(panel, 0, mode.height / 2)
        const selected = grabImage(panel)
        keyClick(Qt.Key_Tab)
        tryCompare(mode, "visualFocus", true)
        waitForRendering(panel, 250)
        const focused = grabImage(panel)
        let changed = false
        for (let x = edge.x; x < edge.x + 3; x++)
            changed = changed || !Qt.colorEqual(selected.pixel(x, edge.y), focused.pixel(x, edge.y))
        verify(changed, "Focus is indistinguishable from selection")
        keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
        tryCompare(previous, "visualFocus", true)
        verify(mode.selected)
    }
}
