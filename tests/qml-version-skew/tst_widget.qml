import QtQuick
import QtTest
import "widget/contents/ui" as Pods

TestCase {
    name: "WidgetServiceVersionSkew"
    when: windowShown
    width: 420
    height: 350
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Listening { id: listening; width: parent.width; api: bridge }

    function test_listening_mode_and_zero_setting() {
        tryVerify(() => bridge.ready, 10000)
        const anc = findChild(listening, "mode2")
        const adaptive = findChild(listening, "mode4")
        verify(anc.enabled)
        verify(adaptive.selected)
        mouseClick(anc)
        tryVerify(() => anc.selected && anc.enabled && bridge.state.device.settings.mode === 2)

        let accepted = false
        bridge.send("press", 2, ok => accepted = ok)
        tryVerify(() => accepted && bridge.settings.press === 2)
        accepted = false
        bridge.send("press", 0, ok => accepted = ok)
        tryVerify(() => accepted && bridge.settings.press === 0 && bridge.state.device.settings.press === 0)
    }
}
