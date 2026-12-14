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
        return [{tag: "protect", button: "keepStereo", mode: 2},
                {tag: "plain", button: "plainHD", mode: 1}]
    }

    function test_consent(data) {
        mouseClick(openHD())
        compare(bridge.commands.length, 0)
        const choice = findChild(mic, data.button)
        tryVerify(() => choice.visible && choice.enabled)
        mouseClick(choice)
        compare(bridge.commands, [["sessionHD", data.mode]])
        verify(!choice.visible)
    }

    function test_keep_available_data() {
        return [{tag: "plain", button: "plainHD", mode: 1},
                {tag: "stereo", button: "keepStereo", mode: 2}]
    }

    function test_keep_available(data) {
        mouseClick(openHD())
        const remember = findChild(mic, "rememberHD")
        verify(remember && remember.visible && !remember.enabledValue)
        mouseClick(remember)
        verify(remember.enabledValue)
        mouseClick(findChild(mic, data.button))
        compare(bridge.commands, [["rememberHD", data.mode]])
        bridge.state = Object.assign({}, bridge.state, {hdMic: "active", rememberedHD: data.mode === 2 ? "stereo" : "plain"})
        verify(bridge.capturing)
        bridge.state = Object.assign({}, bridge.state, {hdMic: "ready"})
        verify(!bridge.capturing && bridge.micEnabled)
        const option = openHD()
        verify(option.checked)
        mouseClick(option)
        compare(bridge.commands[1], ["hdMic", 0])
    }

    function test_forget_when_stereo_unavailable() {
        bridge.state = Object.assign({}, bridge.state, {hdMic: null, rememberedHD: "stereo"})
        const forget = findChild(mic, "forgetHD")
        verify(forget && forget.visible)
        mouseClick(forget)
        compare(bridge.commands, [["hdMic", 0]])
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
        const remember = findChild(mic, "rememberHD")
        mouseClick(remember)
        verify(remember.enabledValue)
        const cancel = findChild(mic, "cancelHD")
        tryVerify(() => cancel.visible)
        mouseClick(cancel)
        verify(!cancel.visible)
        verify(!remember.enabledValue)
        compare(bridge.commands.length, 0)
    }

    function test_change_pair() {
        mouseClick(openHD())
        const choice = findChild(mic, "keepStereo")
        tryVerify(() => choice.visible)
        const remember = findChild(mic, "rememberHD")
        mouseClick(remember)
        verify(remember.enabledValue)
        bridge.state = Object.assign({}, bridge.state, {current: "second"})
        verify(!remember.enabledValue)
        verify(!choice.visible)
        compare(bridge.commands.length, 0)
    }
}
