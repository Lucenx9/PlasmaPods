import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "SettingsLoading"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function test_create_sections_only_on_first_visit() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        panel.preferences = true
        const back = findChild(panel, "preferences")
        const sections = [
            ["Profiles", "saveProfile"], ["Hardware", "chime"],
            ["Desktop", "indicator"], ["Diagnostics", "serialToggle"]
        ]
        for (const [page, name] of sections) {
            verify(!findChild(panel, name), page + " created before its first visit")
            const entry = findChild(panel, "open" + page)
            entry.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
            const control = findChild(panel, name)
            verify(control?.visible && control.enabled, page)
            verify(back.activeFocus, page)
            keyClick(Qt.Key_Tab)
            verify(!back.activeFocus, page)
            keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
            verify(back.activeFocus, page)
            keyClick(Qt.Key_Space)
            verify(entry.activeFocus && !control.visible && !control.enabled, page)
            keyClick(Qt.Key_Space)
            verify(findChild(panel, name) === control, page)
            verify(control.visible && control.enabled, page)
            keyClick(Qt.Key_Space)
        }
    }
}
