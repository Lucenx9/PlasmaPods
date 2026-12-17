import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "SettingsKeyboard"
    when: windowShown
    visible: true
    width: 402
    height: 562

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function test_tab_and_space_open_settings_pages() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        const back = findChild(panel, "preferences")
        const audio = findChild(panel, "openAudio")
        back.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryVerify(() => panel.preferences && audio.visible)
        const pages = ["Audio", "Profiles", "Hardware", "Desktop", "Nearby", "History", "Diagnostics", "Updates"]
        const entries = pages.map(page => findChild(panel, "open" + page)).filter(entry => entry.visible)
        for (const entry of entries) {
            keyClick(Qt.Key_Tab)
            verify(entry.activeFocus, "Tab should reach " + entry.objectName)
        }
        keyClick(Qt.Key_Tab)
        verify(findChild(panel, "languagePicker").activeFocus)
        for (const entry of entries.reverse()) {
            keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
            verify(entry.activeFocus, "Shift+Tab should reach " + entry.objectName)
        }
        keyClick(Qt.Key_Space)
        tryVerify(() => !audio.visible && findChild(panel, "output").visible)
    }
}
