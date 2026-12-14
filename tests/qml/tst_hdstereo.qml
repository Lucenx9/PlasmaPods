import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "HdStereo"
    when: windowShown
    visible: true
    width: 335
    height: 500

    Pods.Bridge {
        id: bridge
        property var commands: []
        function watch() {}
        function send(key, value, finished) { commands.push([key, value]) }
    }
    Pods.Microphone { id: mic; api: bridge; width: parent.width }

    function init() {
        bridge.commands = []
        bridge.state = {status: "ready", current: "first", device: {model: {}}, hdMic: "off"}
    }

    function openHD() {
        mouseClick(findChild(mic, "micPicker"))
        const menu = findChild(mic, "micOptions")
        tryCompare(menu, "opened", true)
        const hd = findChild(menu, "hdMic")
        verify(hd.visible)
        return hd
    }

    function test_headset() {
        bridge.state = Object.assign({}, bridge.state, {hdMic: null})
        verify(mic.visible)
        verify(findChild(mic, "micStatus").visible)
        verify(!openHD().enabled)
        findChild(mic, "micOptions").close()
    }

    function test_consent_data() {
        return [{tag: "protect", button: "keepStereo", command: "hdMicStereo"},
                {tag: "plain", button: "plainHD", command: "hdMic"}]
    }

    function test_consent(data) {
        mouseClick(openHD())
        compare(bridge.commands.length, 0)
        const choice = findChild(mic, data.button)
        tryVerify(() => choice.visible && choice.enabled)
        mouseClick(choice)
        compare(bridge.commands, [[data.command, 1]])
        verify(!choice.visible)
    }

    function test_without_policy() {
        bridge.state = Object.assign({}, bridge.state, {hdMic: "unmanaged"})
        verify(bridge.micEnabled)
        const status = findChild(mic, "micStatus")
        verify(status.visible && status.text.includes("PlasmaPods HD"))
        mouseClick(openHD())
        compare(bridge.commands, [["hdMic", 0]])
    }

    function test_cancel() {
        mouseClick(openHD())
        const cancel = findChild(mic, "cancelHD")
        tryVerify(() => cancel.visible)
        mouseClick(cancel)
        verify(!cancel.visible)
        compare(bridge.commands.length, 0)
    }

    function test_change_pair() {
        mouseClick(openHD())
        const choice = findChild(mic, "keepStereo")
        tryVerify(() => choice.visible)
        bridge.state = Object.assign({}, bridge.state, {current: "second"})
        verify(!choice.visible)
        compare(bridge.commands.length, 0)
    }
}
