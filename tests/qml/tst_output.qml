import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "Output"
    when: windowShown
    width: 402
    height: 562
    visible: true

    property var commands: []
    property var deliver
    readonly property var slider: findChild(panel, "volume")
    readonly property var percentage: findChild(panel, "volumeLabel")
    readonly property var mute: findChild(panel, "mute")
    Pods.Bridge {
        id: bridge
        function call(method, args, callback) {
            if (method === "Wait") test.deliver = callback
            else test.commands.push({method, args, reply: callback})
        }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function snapshot(revision, volume = 50, muted = false, current = "demo-0", status = "ready") {
        tryVerify(() => !!deliver)
        const reply = deliver
        deliver = null
        reply({value: JSON.stringify({status, current, revision, volume, muted, savedControls: {}})})
    }
    function init() {
        commands = []
        snapshot(10)
        verify(waitForPolish(test.Window.window))
        slider.forceActiveFocus()
    }
    function cleanup() { snapshot(undefined, null, false, "demo-0", "offline") }
    function accept(index, revision) { commands[index].reply({value: String(revision)}) }
    function reject(index) { commands[index].reply({isError: true, error: {message: "Command failed"}}) }
    function check(volume, muted) {
        compare(slider.value, volume)
        compare(percentage.text, volume + "%")
        compare(mute.Accessible.name, bridge.translate(muted ? "Unmute" : "Mute"))
    }

    function test_default_output_follows_the_selected_pair() {
        const pairs = [{id:"one", name:"Buds", connected:true}, {id:"two", name:"Buds", connected:true}]
        const selected = {status:"ready", current:"two", pairs, language:1, codec:"AAC", volume:0}
        bridge.state = selected
        compare(panel.sub, "Connected · AAC")
        bridge.state = Object.assign({}, selected, {default_output:true})
        compare(panel.sub, "Connected · Default output · AAC")
        bridge.state = Object.assign({}, selected, {current:"one", default_output:false})
        compare(panel.sub, "Connected · AAC")
        bridge.state = Object.assign({}, selected, {language:2, default_output:true})
        compare(panel.sub, "Connesse · Uscita predefinita · AAC")
        bridge.state = Object.assign({}, selected, {volume:null, default_output:true})
        compare(panel.sub, "Connected · AAC")
        snapshot(11, null, false, "two", "offline")
        verify(!findChild(panel, "connectionStatus").visible)
        bridge.state = selected
        compare(panel.sub, "Connected · AAC")
        bridge.state = Object.assign({}, selected, {pairs:[pairs[1]], default_output:true})
        compare(panel.sub, "Connected · AAC")
        compare(commands, [])
    }

    function test_reply_first() {
        slider.value = 66
        mouseClick(mute)
        compare(commands.map(c => c.method), ["SetFor", "SetFor"])
        compare(commands.map(c => c.args), [["demo-0", "volume", "66"], ["demo-0", "mute", "1"]])
        accept(0, 12)
        accept(1, 13)
        snapshot(11, 55)
        check(66, true)
        snapshot(12, 65)
        check(65, true)
        // Wait skipped the mute change and a later external change undid it.
        snapshot(14, 65, false)
        check(65, false)
        compare(commands.length, 2)
    }

    function test_snapshot_first() {
        slider.value = 66
        mouseClick(mute)
        snapshot(13, 65, false)
        check(66, true)
        accept(1, 12)
        accept(0, 11)
        check(65, false)
        compare(commands.length, 2)
    }

    function test_unchanged_revision() {
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        accept(0, 10)
        accept(1, 10)
        check(50, false)
        compare(commands.length, 2)
    }

    function test_held_key_waits_for_replies() {
        keyPress(Qt.Key_Right)
        for (let i = 0; i < 20; i++) slider.step(1, true)
        check(52, false)
        accept(0, 11)
        slider.step(1, true)
        keyRelease(Qt.Key_Right)
        compare(commands.map(c => c.args[2]), ["51", "52", "53"])
    }

    function test_sessions_data() {
        return [{tag: "switch"}, {tag: "reconnect"}, {tag: "restart"}, {tag: "output-loss"}]
    }
    function test_sessions(data) {
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        accept(0, 11)
        check(51, true)
        if (data.tag === "reconnect") snapshot(13, null, false, "demo-0", "offline")
        if (data.tag === "output-loss") {
            snapshot(13, null)
            verify(!slider.enabled && !mute.enabled)
        }
        const pair = data.tag === "switch" ? "demo-1" : "demo-0"
        snapshot(data.tag === "restart" ? 1 : 14, 0, false, pair)
        check(0, false)
        accept(1, 12)
        check(0, false)
        slider.forceActiveFocus()
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        compare(commands.slice(2).map(c => c.args), [[pair, "volume", "1"], [pair, "mute", "1"]])
    }

    function test_older_service_data() { return [{tag: "reply-first"}, {tag: "snapshot-first"}] }
    function test_older_service(data) {
        snapshot(undefined)
        slider.value = 0
        mouseClick(mute)
        if (data.tag === "snapshot-first") snapshot(undefined, 1, true)
        check(0, true)
        accept(0, "ok")
        accept(1, "ok")
        if (data.tag === "reply-first") {
            check(50, false)
            snapshot(undefined, 1, true)
        }
        check(1, true)
        compare(commands.length, 2)
    }

    function test_reverse_data() {
        return [{tag: "before-replies"}, {tag: "after-replies"}]
    }
    function test_reverse(data) {
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        if (data.tag === "after-replies") {
            accept(0, 11)
            accept(1, 12)
        }
        slider.forceActiveFocus()
        keyClick(Qt.Key_Left)
        mouseClick(mute)
        compare(commands.map(c => c.args[2]), ["51", "1", "50", "0"])
        accept(2, 13)
        accept(3, 14)
        snapshot(12, 51, true)
        if (data.tag === "before-replies") {
            accept(0, 11)
            accept(1, 12)
        }
        check(50, false)
        snapshot(14)
        snapshot(15, 51, true)
        check(51, true)
        compare(commands.length, 4)
    }

    function test_earlier_rejection_after_reversal() {
        const y = slider.height / 2
        mouseClick(slider, slider.width * 0.8, y)
        verify(slider.value > 70)
        mouseClick(slider, slider.width / 2, y)
        compare(commands[1].args[2], "50")
        accept(1, 12)
        reject(0)
        snapshot(11, 51)
        compare(slider.value, 50)
        snapshot(12, 49)
        compare(slider.value, 49)
        compare(commands.length, 2)
    }

    function test_rejected_follow_up_data() {
        return [{tag: "in-flight"}, {tag: "accepted"}, {tag: "fresh-reading"}]
    }
    function test_rejected_follow_up(data) {
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        if (data.tag !== "in-flight") {
            accept(0, 11)
            accept(1, 12)
        }
        slider.forceActiveFocus()
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        if (data.tag === "fresh-reading") snapshot(13, 65)
        reject(2)
        reject(3)
        const fresh = data.tag === "fresh-reading"
        check(fresh ? 65 : 51, !fresh)
        if (data.tag === "in-flight") {
            accept(0, 11)
            accept(1, 12)
            snapshot(12, 51, true)
        }
        slider.forceActiveFocus()
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        compare(commands.slice(4).map(c => c.args[2]), fresh ? ["66", "1"] : ["52", "0"])
    }

    function test_output_returns_data() {
        return [{tag: "late-reply", volume: 20, muted: true}, {tag: "zero", volume: 0, muted: false}]
    }
    function test_output_returns(data) {
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        accept(1, 12)
        snapshot(13, null)
        verify(!slider.enabled && !mute.enabled)
        if (data.tag === "zero") accept(0, 11)
        snapshot(14, data.volume, data.muted)
        check(data.volume, data.muted)
        compare(commands.length, 2)
        slider.forceActiveFocus()
        keyClick(Qt.Key_Right)
        mouseClick(mute)
        if (data.tag === "late-reply") accept(0, 11)
        check(data.volume + 1, !data.muted)
        compare(commands.slice(2).map(c => c.args[2]), [String(data.volume + 1), data.muted ? "0" : "1"])
    }

    function test_drag_data() {
        return [{tag: "reading"}, {tag: "loss"}, {tag: "switch"}, {tag: "restart"}]
    }
    function test_drag(data) {
        snapshot(11, 0)
        const y = slider.height / 2
        mousePress(slider, slider.width / 2, y)
        mouseMove(slider, slider.width * 0.75, y)
        keyClick(Qt.Key_Shift)
        const position = slider.position
        verify(slider.pressed && position > 0.6)
        compare(commands.length, 0)
        if (data.tag === "loss") {
            snapshot(12, null)
            compare(percentage.text, bridge.translate("Output unavailable"))
            snapshot(13, 0)
        } else if (data.tag === "switch") snapshot(12, 0, false, "demo-1")
        else if (data.tag === "restart") snapshot(1, 0)
        else {
            snapshot(12, 15)
            compare(slider.position, position)
        }
        compare(percentage.text, data.tag === "reading" ? Math.round(position * 100) + "%" : "0%")
        mouseRelease(slider, slider.width * 0.75, y)
        if (data.tag === "reading") {
            compare(commands[0].args, ["demo-0", "volume", String(Math.round(position * 100))])
            reject(0)
            compare(slider.value, 15)
            compare(commands.length, 1)
        } else {
            compare(commands.length, 0)
            compare(slider.value, 0)
            compare(slider.position, 0)
        }
    }

    function test_mute_press_across_restart() {
        mousePress(mute)
        verify(mute.pressed)
        snapshot(1)
        mouseRelease(mute)
        compare(commands.length, 0)
    }

    function test_mute_press_cancels_when_mute_changes_externally_data() {
        return [{tag: "mouse", mouse: true}, {tag: "keyboard"}]
    }

    function test_mute_press_cancels_when_mute_changes_externally(data) {
        mute.forceActiveFocus(Qt.TabFocusReason)
        if (data.mouse) mousePress(mute)
        else keyPress(Qt.Key_Space)
        verify(mute.pressed)
        snapshot(11, 50, true)
        if (data.mouse) mouseRelease(mute)
        else keyRelease(Qt.Key_Space)
        compare(commands.length, 0)
        // A new click now unmutes normally.
        mouseClick(mute)
        compare(commands[0].args, ["demo-0", "mute", "0"])
    }

    function test_held_arrow_data() {
        return [{tag: "switch"}, {tag: "reconnect"}, {tag: "restart"}, {tag: "refresh"}]
    }
    function test_held_arrow(data) {
        keyPress(Qt.Key_Right)
        // Qt Quick Test cannot set the auto-repeat flag on keyPress.
        slider.step(1, true)
        accept(0, 11)
        if (data.tag === "reconnect") snapshot(13, null, false, "demo-0", "offline")
        const pair = data.tag === "switch" ? "demo-1" : "demo-0"
        snapshot(data.tag === "restart" ? 1 : 14, 50, false, pair)
        slider.step(1, true)
        keyRelease(Qt.Key_Right)
        const count = data.tag === "refresh" ? 3 : 2
        compare(commands.length, count)
        slider.forceActiveFocus()
        keyClick(Qt.Key_Right)
        compare(commands[count].args, [pair, "volume", count === 3 ? "54" : "51"])
    }

    function test_arrow_held_elsewhere_data() {
        return [{tag: "revision"}, {tag: "legacy"}]
    }
    function test_arrow_held_elsewhere(data) {
        const legacy = data.tag === "legacy"
        if (legacy) snapshot(undefined)
        keyClick(Qt.Key_Right)
        accept(0, legacy ? "ok" : 11)
        snapshot(legacy ? undefined : 11, 51)
        mute.forceActiveFocus()
        verify(!slider.activeFocus)
        keyPress(Qt.Key_Right)
        slider.forceActiveFocus()
        slider.step(1, true)
        keyRelease(Qt.Key_Right)
        compare(commands.length, 1)
        keyClick(Qt.Key_Right)
        compare(commands[1].args, ["demo-0", "volume", "52"])
    }

    function test_accessible_value() {
        slider.value = 0
        compare(commands[0].args, ["demo-0", "volume", "0"])
        reject(0)
        compare(slider.value, 50)
        slider.enabled = false
        slider.value = 25
        compare(slider.value, 50)
        slider.visible = false
        slider.enabled = true
        slider.value = 75
        slider.visible = true
        snapshot(11, null)
        slider.value = 30
        snapshot(12, 80, null)
        verify(!mute.enabled)
        snapshot(13, 80)
        compare(slider.value, 80)
        compare(commands.length, 1)
    }
}
