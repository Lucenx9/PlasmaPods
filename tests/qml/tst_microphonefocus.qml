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
        tryVerify(() => findChild(panel, "pauseLast").visualFocus)
    }
}
