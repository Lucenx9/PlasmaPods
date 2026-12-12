import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "PlasmaPods"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function init() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true, "Il test richiede il servizio demo")
    }
    function test_unknown_values() {
        const original = bridge.state
        try {
            bridge.state = {status:"ready", demo:true, modes:[3,4], device:{settings:{mode:4},levels:[],charging:[]}}
            compare(findChild(panel, "conversation").known, false)
            compare(findChild(panel, "adaptiveLevel").visible, false)
            bridge.state = {status:"ready", demo:true, modes:[3,4], device:{settings:{mode:4},sent:{conversation:1},levels:[],charging:[]}}
            compare(findChild(panel, "conversation").enabledValue, true)
            verify(findChild(panel, "conversation").text.includes("inviato"))
        } finally {
            bridge.state = original
        }
    }
    function test_adaptive_noise_direction() {
        const slider = findChild(panel, "noiseAllowed")
        compare(slider.value, 58)
        slider.forceActiveFocus()
        mouseClick(slider, slider.width - 1, slider.height / 2)
        tryVerify(() => bridge.settings.level === 0)
        mouseClick(slider, 1, slider.height / 2)
        tryVerify(() => bridge.settings.level === 100)
    }
    function test_buttons() {
        tryCompare(bridge, "ready", true)
        mouseClick(findChild(panel, "preferences"))
        tryCompare(panel, "preferences", true)
        mouseClick(findChild(panel, "preferences"))
        mouseClick(findChild(panel, "mode2"))
        tryVerify(() => bridge.settings.mode === 2)
        mouseClick(findChild(panel, "pause"))
        tryVerify(() => !bridge.state.pause)
    }
    function test_command_error_survives_unrelated_updates() {
        bridge.send("mode", 99)
        tryVerify(() => bridge.failure.length > 0)
        const message = bridge.failure
        bridge.call("Set", ["volume", "77"], () => {})
        tryVerify(() => bridge.state.volume === 77)
        compare(bridge.failure, message)
        bridge.send("volume", 62)
        tryCompare(bridge, "failure", "")
    }
    function test_commands() {
        tryCompare(bridge, "ready", true, 4000)
        compare(bridge.state.device.levels[0], 86)
        bridge.send("mode", 3)
        tryVerify(() => bridge.settings.mode === 3)
        bridge.send("mode", 4)
        tryVerify(() => bridge.settings.mode === 4)
    }
}
