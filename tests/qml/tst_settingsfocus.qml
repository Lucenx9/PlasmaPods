import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "SettingsFocus"
    when: windowShown
    width: 335
    height: 345
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function init() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        findChild(panel, "preferences").forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryVerify(() => findChild(panel, "openAudio").visible && panel.contentHeight > height)
        waitForRendering(panel, 250)
    }

    function cleanup() {
        panel.preferences = false
    }

    function checkFocus(name) {
        const item = findChild(panel, name)
        tryVerify(() => item.activeFocus && item.visible, 500, "Expected focus on " + name)
        tryVerify(() => {
            const y = item.mapToItem(panel, 0, 0).y
            return y >= 0 && y + item.height <= panel.height
        }, 500, name + " is outside the viewport")
    }

    function test_tab_reveals_lower_entries() {
        for (const page of ["Audio", "Profiles", "Hardware", "Desktop", "Nearby", "History", "Diagnostics", "Updates"]) {
            keyClick(Qt.Key_Tab)
            checkFocus("open" + page)
        }
        keyClick(Qt.Key_Tab)
        checkFocus("languagePicker")
    }

    function test_backtab_reveals_upper_entries() {
        findChild(panel, "openProfiles").forceActiveFocus(Qt.TabFocusReason)
        panel.contentY = panel.contentHeight - panel.height
        keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
        checkFocus("openAudio")
    }

    function test_mouse_does_not_scroll_to_a_hidden_keyboard_target() {
        const audio = findChild(panel, "openAudio")
        mouseClick(audio)
        const restore = findChild(panel, "restore")
        tryVerify(() => restore.visible && panel.contentHeight > panel.height)
        restore.forceActiveFocus(Qt.MouseFocusReason)
        waitForRendering(panel, 250)
        compare(panel.contentY, 0)
    }

    function test_entry_below_fold_is_restored() {
        const entry = findChild(panel, "openDiagnostics")
        entry.forceActiveFocus(Qt.TabFocusReason)
        checkFocus("openDiagnostics")
        keyClick(Qt.Key_Space)
        checkFocus("preferences")
        keyClick(Qt.Key_Space)
        checkFocus("openDiagnostics")
    }

    function test_dismiss_forget_returns_focus_to_button() {
        findChild(panel, "openDiagnostics").forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        const forget = findChild(panel, "forgetPair")
        forget.forceActiveFocus(Qt.TabFocusReason)
        checkFocus("forgetPair")
        keyClick(Qt.Key_Space)
        const dialog = findChild(forget.parent, "confirmForget")
        tryVerify(() => findChild(dialog, "cancelForget").activeFocus)
        keyClick(Qt.Key_Escape)
        tryCompare(dialog, "visible", false)
        checkFocus("forgetPair")
    }

    function test_return_from_short_section() {
        const entry = findChild(panel, "openHistory")
        entry.forceActiveFocus(Qt.TabFocusReason)
        checkFocus("openHistory")
        keyClick(Qt.Key_Space)
        checkFocus("preferences")
        tryVerify(() => panel.contentHeight < panel.height)
        keyClick(Qt.Key_Space)
        tryVerify(() => panel.contentHeight > panel.height)
        checkFocus("openHistory")
    }

    function test_enter_section_and_return() {
        keyClick(Qt.Key_Tab)
        checkFocus("openAudio")
        keyClick(Qt.Key_Space)
        checkFocus("preferences")
        keyClick(Qt.Key_Tab)
        checkFocus("output")
        keyClick(Qt.Key_Backtab, Qt.ShiftModifier)
        checkFocus("preferences")
        keyClick(Qt.Key_Space)
        checkFocus("openAudio")
    }
}
