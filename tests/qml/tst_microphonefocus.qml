import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "MicrophoneFocus"
    when: windowShown
    visible: true
    width: 335
    height: 562

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent; preferences: true }

    function test_reveal_hd_setup() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        // A pair with the legacy first-time setup still offers standby.
        const original = bridge.state
        bridge.state = Object.assign({}, original, {hdMic: "off", rememberedHD: null,
            hdMicKeepOn: false, hdMicDefault: false, hdMicOfferStandby: true})
        try {
            checkSetupLayout()
        } finally {
            bridge.state = original
        }
    }

    function checkSetupLayout() {
        const entry = findChild(panel, "openAudio")
        if (entry.visible) mouseClick(entry)
        const hd = findChild(panel, "hdMic")
        const enable = findChild(panel, "enableHD")
        const viewport = panel.contentItem.parent
        tryVerify(() => hd.visible && hd.width > 0)
        panel.contentY = 0
        waitForRendering(panel, 250)
        mouseClick(hd)
        tryVerify(() => enable.visible && enable.mapToItem(hd, 0, 0).y > hd.height)
        waitForRendering(panel, 250)
        tryVerify(() => hd.mapToItem(viewport, 0, 0).y >= 0 &&
            enable.mapToItem(viewport, 0, enable.height).y <= viewport.height, 500,
            "Keep both HD actions in view when the setup fits")
        const advanced = findChild(panel, "advancedHD")
        mouseClick(advanced)
        tryVerify(() => findChild(panel, "hdMicDictation").visible)
        waitForRendering(panel, 250)
        tryVerify(() => advanced.mapToItem(viewport, 0, 0).y >= 0 &&
            enable.mapToItem(viewport, 0, enable.height).y <= viewport.height, 500,
            "Show the advanced options and the confirmation together")
        mouseClick(advanced)
        tryVerify(() => hd.mapToItem(viewport, 0, 0).y >= 0)
        mouseClick(hd)
        verify(!enable.visible && !bridge.micEnabled)
        waitForRendering(panel, 250)
        tryVerify(() => panel.contentY <= Math.max(0, panel.contentHeight - panel.height), 500,
            "Cancelling setup should leave no empty space below the page")
    }

    function test_return_to_microphone_data() {
        return [{tag: "keyboard", keyboard: true}, {tag: "pointer", keyboard: false}]
    }

    function test_return_to_microphone(data) {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        const entry = findChild(panel, "openAudio")
        if (entry.visible) mouseClick(entry)
        const picker = findChild(panel, "micPicker")
        const menu = findChild(panel, "micOptions")
        tryVerify(() => picker.visible && picker.width > 0)
        waitForRendering(panel, 250)
        if (data.keyboard) {
            picker.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
        } else {
            findChild(panel, "preferences").forceActiveFocus(Qt.MouseFocusReason)
            mouseClick(picker)
        }
        tryCompare(menu, "opened", true)
        keyClick(Qt.Key_Down)
        tryVerify(() => menu.currentIndex >= 0)
        keyClick(Qt.Key_Escape)
        tryVerify(() => !menu.visible && picker.activeFocus)
        compare(picker.visualFocus, data.keyboard)
        keyClick(Qt.Key_Tab)
        const hd = findChild(panel, "hdMic")
        tryVerify(() => hd.visualFocus)
        keyClick(Qt.Key_Tab)
        if (bridge.micEnabled || bridge.state.hdMicKeepOn) {
            tryVerify(() => findChild(panel, "hdMicKeepOn").visualFocus)
            keyClick(Qt.Key_Tab)
        }
        tryVerify(() => findChild(panel, "pauseLast").visualFocus)
    }
}
