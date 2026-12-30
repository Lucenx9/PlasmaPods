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

    function initTestCase() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true, "This test requires the demo service")
    }

    function init() {
        verify(waitForPolish(panel.Window.window))
    }

    function cleanup() { panel.preferences = false }

    function test_back_stays_reachable_data() {
        return [{tag: "pointer", pointer: true}, {tag: "accessible", pointer: false}]
    }

    function test_back_stays_reachable(data) {
        const back = findChild(panel, "preferences")
        mouseClick(back)
        const audio = findChild(panel, "openAudio")
        tryVerify(() => audio.visible && audio.width > 0)
        verify(waitForPolish(panel.Window.window))
        mouseClick(audio)
        const restore = findChild(panel, "restore")
        tryVerify(() => restore.visible && panel.contentHeight > panel.height + back.height)
        verify(waitForPolish(panel.Window.window))
        const start = back.mapToItem(panel, back.width / 2, back.height / 2)
        panel.contentY = panel.contentHeight - panel.height
        verify(waitForPolish(panel.Window.window))
        compare(back.mapToItem(panel, back.width / 2, back.height / 2), start)
        compare(back.Accessible.name, bridge.translate("Back"))
        verify(restore.mapToItem(panel, 0, restore.height).y <= panel.height)
        // Qt dispatches the native ToolButton press through this method.
        if (data.pointer) mouseClick(panel, start.x, start.y)
        else back.accessiblePressAction()
        tryVerify(() => audio.visible && panel.contentY === 0)
    }

    function test_tab_returns_to_visible_back_button_data() {
        return [{tag: "idle", mic: false}, {tag: "microphone", mic: true}]
    }

    function test_tab_returns_to_visible_back_button(data) {
        const back = findChild(panel, "preferences")
        const audio = findChild(panel, "openAudio")
        // Clear any pointer focus on the same button before simulating Tab.
        panel.forceActiveFocus()
        back.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryVerify(() => audio.visible && audio.width > 0)
        verify(back.visualFocus)
        audio.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        const restore = findChild(panel, "restore")
        tryVerify(() => restore.visible && panel.contentHeight > panel.height + back.height)
        const original = bridge.state
        try {
            bridge.state = Object.assign({}, original, {hdMic: data.mic ? "active" : "off"})
            verify(waitForPolish(panel.Window.window))
            panel.contentY = panel.contentHeight - panel.height
            restore.forceActiveFocus(Qt.TabFocusReason)
            const end = panel.contentY
            const stop = back.nextItemInFocusChain(false)
            if (data.mic) compare(stop.icon?.name, bridge.micSymbol)
            for (const action of data.mic ? [stop, back] : [back]) {
                keyClick(Qt.Key_Tab)
                tryVerify(() => action.visualFocus)
                verify(waitForPolish(panel.Window.window))
                compare(panel.contentY, end)
                verify(action.mapToItem(panel, 0, 0).y >= 0, action.objectName + " is clipped")
            }
        } finally {
            bridge.state = original
        }
    }
}
