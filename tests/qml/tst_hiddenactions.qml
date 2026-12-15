import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "HiddenActions"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent; preferences: true }

    function test_hidden_main() {
        tryCompare(bridge, "ready", true)
        panel.preferences = false
        const button = findChild(panel, "pause")
        tryVerify(() => button.visible && button.enabled)
        button.forceActiveFocus(Qt.TabFocusReason)
        verify(button.activeFocus)
        panel.preferences = true
        tryVerify(() => !button.visible)
        const commands = bridge.commandId
        keyClick(Qt.Key_Space)
        compare(bridge.commandId, commands, "Hidden pause toggle fired")
        verify(!button.activeFocus)
    }

    Pods.Toggle {
        id: unknown
        api: bridge
        known: false
        enabledValue: false
        symbol: "audio-volume-high"
        visible: false
    }

    function test_unknown_menu() {
        tryCompare(bridge, "ready", true)
        unknown.visible = true
        unknown.clicked()
        const menu = findChild(unknown, "toggleOptions")
        tryCompare(menu, "opened", true)
        bridge.send("select", "demo-1")
        tryCompare(bridge, "current", "demo-1")
        tryCompare(menu, "visible", false, 500)
        unknown.clicked()
        tryCompare(menu, "opened", true)
        unknown.visible = false
        tryCompare(menu, "visible", false, 500)
    }

    function test_hidden_disconnect() {
        tryCompare(bridge, "ready", true)
        panel.preferences = true
        const button = findChild(panel, "disconnectPair")
        tryVerify(() => button.visible && button.enabled)
        button.forceActiveFocus(Qt.TabFocusReason)
        verify(button.activeFocus)
        findChild(panel, "openAudio").clicked()
        tryVerify(() => !button.visible)
        const commands = bridge.commandId
        keyClick(Qt.Key_Space)
        compare(bridge.commandId, commands, "Hidden disconnect fired")
        verify(!button.activeFocus)
    }

    function cleanup() {
        panel.preferences = false
        panel.preferences = true
        if (bridge.state.demo && bridge.current === "demo-1") {
            bridge.send("select", "demo-0")
            tryCompare(bridge, "current", "demo-0")
        }
    }

    function test_open_picker_on_pair_switch() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        tryCompare(bridge, "current", "demo-0")
        const field = findChild(panel, "languagePicker")
        tryCompare(field, "visible", true)
        field.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(field.popup, "opened", true)
        keyClick(Qt.Key_Down)
        bridge.send("select", "demo-1")
        tryCompare(bridge, "current", "demo-1")
        tryCompare(field.popup, "visible", false, 500)
        const commands = bridge.commandId
        keyClick(Qt.Key_Return)
        compare(bridge.commandId, commands)
    }

    function test_held_button_data() {
        return [{tag: "mouse", name: "pause", mouse: true}, {tag: "keyboard", name: "pause"},
                {tag: "mode", name: "mode2"}, {tag: "mute", name: "mute"},
                {tag: "disconnect", name: "disconnectPair"}, {tag: "microphone", name: "stopMic"},
                {tag: "late-volume-mouse", name: "mute", lateVolume: true, mouse: true},
                {tag: "late-volume-key", name: "mute", lateVolume: true}]
    }

    function test_held_button(data) {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        tryCompare(bridge, "current", "demo-0")
        panel.preferences = data.name === "disconnectPair"
        if (data.name === "stopMic") {
            bridge.send("hdMic", 1)
            tryVerify(() => bridge.micEnabled)
        }
        const original = bridge.state
        const button = findChild(panel, data.name)
        tryVerify(() => button.visible && button.enabled)
        waitForRendering(button, 250)
        button.forceActiveFocus(Qt.TabFocusReason)
        if (data.mouse) mousePress(button)
        else keyPress(Qt.Key_Space)
        verify(button.pressed)
        try {
            if (data.lateVolume) {
                if (data.mouse) mouseMove(button, -5, button.height / 2)
                bridge.state = Object.assign({}, original, {current: "demo-1", volume: null})
                verify(!button.enabled)
                bridge.state = Object.assign({}, bridge.state, {volume: 60})
            } else {
                bridge.send("select", "demo-1")
                tryCompare(bridge, "current", "demo-1")
            }
            const commands = bridge.commandId
            if (data.mouse) mouseRelease(button)
            else {
                // Model the extra release/press from a repeating Space key.
                if (data.tag === "keyboard" || data.lateVolume) {
                    keyRelease(Qt.Key_Space)
                    keyPress(Qt.Key_Space)
                }
                keyRelease(Qt.Key_Space)
            }
            if (data.lateVolume) verify(button.enabled, "Mute stayed disabled after volume became available")
            compare(bridge.commandId, commands, "A held button sent a command to the new pair")
        } finally {
            if (data.lateVolume) bridge.state = original
        }
    }

    function test_switch_pair_data() {
        return [{tag: "toggle", name: "resume"}, {tag: "menu", name: "micPicker"}]
    }

    function test_switch_pair(data) {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        tryCompare(bridge, "current", "demo-0")
        const audio = findChild(panel, "openAudio")
        tryVerify(() => audio.visible && audio.width > 0)
        audio.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        const control = findChild(panel, data.name)
        const menu = findChild(panel, "micOptions")
        tryVerify(() => control.visible && control.enabled)
        control.forceActiveFocus(Qt.TabFocusReason)
        if (data.name === "micPicker") {
            keyClick(Qt.Key_Space)
            tryCompare(menu, "opened", true)
        }
        bridge.send("select", "demo-1")
        tryVerify(() => bridge.headphones && audio.visible && !control.visible && !menu.visible)
        waitForRendering(panel, 250)
        const commands = bridge.commandId
        keyClick(Qt.Key_Space)
        compare(bridge.commandId, commands, "A hidden setting sent a command to the new pair")
        verify(!menu.visible, "The hidden microphone menu reopened")
        verify(!control.activeFocus)
    }
}
