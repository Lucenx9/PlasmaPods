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
        const selected = {status:"ready", current:"two", pairs, language:1, codec:"AAC", volume:0, muted:true}
        bridge.state = selected
        const title = findChild(panel, "outputStatus")
        const action = findChild(panel, "setDefaultOutput")
        verify(!!title && !!action, "Show the output next to volume")
        verify(!title.visible && !action.visible, "An older service can omit the default")
        for (const language of [1, 2]) {
            for (const list of [pairs, [pairs[1]]]) {
                bridge.state = Object.assign({}, selected, {language, pairs:list, default_output:true})
                compare(panel.sub, language === 1 ? "Connected · AAC" : "Connesse · AAC")
                verify(title.visible && !action.visible)
                compare(title.Accessible.name, bridge.translate("Default audio output"))
                check(0, true)
                bridge.state = Object.assign({}, selected, {language, pairs:list, default_output:false})
                verify(!title.visible && action.visible && action.enabled)
                compare(action.Accessible.name, bridge.translate("Use as default audio output"))
            }
        }
        bridge.state = Object.assign({}, selected, {current:"one", default_output:true})
        verify(title.visible && !action.visible)
        bridge.state = Object.assign({}, selected, {volume:null, default_output:true})
        verify(!title.visible && !action.visible)
        snapshot(11, null, false, "two", "offline")
        verify(!findChild(panel, "connectionStatus").visible)
        verify(!title.visible && !action.visible)
        compare(commands, [])
    }

    function test_no_output_replaces_disabled_controls() {
        snapshot(11, null)
        verify(!slider.visible && !mute.visible)
        verify(percentage.visible && percentage.enabled)
        compare(percentage.text, bridge.translate("Output unavailable"))
        snapshot(12, 0)
        verify(slider.visible && mute.visible)
        check(0, false)
        compare(commands, [])
    }

    function route(revision, selected = false, changes = {}) {
        bridge.state = Object.assign({}, bridge.state, {revision, default_output:selected}, changes)
        verify(waitForPolish(panel.Window.window))
    }

    function test_make_default_data() {
        return [{tag:"reply first"}, {tag:"snapshot first"}, {tag:"unchanged"}, {tag:"legacy"}]
    }
    function test_make_default(data) {
        route(11)
        const button = findChild(panel, "setDefaultOutput")
        const title = findChild(panel, "outputStatus")
        verify(!!button && button.visible)
        compare(button.Accessible.role, Accessible.Button)
        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        compare(commands.map(c => [c.method, ...c.args]), [["SetFor", "demo-0", "output", "1"]])
        verify(slider.visualFocus)
        verify(!button.enabled && !title.visible)
        button.accessiblePressAction()
        compare(commands.length, 1)
        if (data.tag === "snapshot first") route(13, true)
        else route(12)
        compare(title.visible, data.tag === "snapshot first")
        accept(0, data.tag === "legacy" ? "ok" : 13)
        if (data.tag === "legacy") {
            verify(!title.visible && button.enabled)
        } else {
            verify(!button.enabled)
            route(13, data.tag !== "unchanged")
            compare(title.visible, data.tag !== "unchanged")
            compare(button.enabled, data.tag === "unchanged")
        }
        compare(commands.length, 1)
    }

    function test_switching_label_fits() {
        width = 335
        try {
            route(11)
            const title = findChild(panel, "outputTitle")
            const status = findChild(panel, "switchingOutput")
            const position = slider.mapToItem(panel, 0, 0)
            mouseClick(findChild(panel, "setDefaultOutput"))
            verify(waitForPolish(panel.Window.window))
            verify(title.visible && status.visible)
            verify(title.contentWidth <= title.width + 1, title.text + " must fit beside the pending status")
            verify(status.contentWidth <= status.width + 1)
            compare(slider.mapToItem(panel, 0, 0), position)
        } finally {
            width = 402
        }
    }

    function test_output_keyboard_in_settings() {
        route(11, false, {pause:true})
        panel.preferences = true
        try {
            findChild(panel, "openAudio").clicked()
            const settings = findChild(panel, "output")
            settings.forceActiveFocus(Qt.TabFocusReason)
            const next = settings.nextItemInFocusChain()
            keyClick(Qt.Key_Space)
            verify(!settings.enabled)
            verify(next.visualFocus)
            compare(commands.length, 1)
        } finally {
            panel.preferences = false
        }
    }

    function test_default_rejection_and_retry_in_settings() {
        route(11)
        const button = findChild(panel, "setDefaultOutput")
        verify(!!button && button.visible)
        button.accessiblePressAction()
        compare(commands.length, 1)
        panel.preferences = true
        try {
            findChild(panel, "openAudio").clicked()
            const settings = findChild(panel, "output")
            verify(settings.visible && !settings.enabled)
            reject(0)
            compare(bridge.lastError, "Command failed")
            verify(settings.enabled)
            settings.accessiblePressAction()
            compare(commands.length, 2)
            compare(bridge.lastError, "")
        } finally {
            panel.preferences = false
        }
        verify(!button.enabled)
        accept(1, 12)
        route(12, true)
        verify(findChild(panel, "outputStatus").visible)
        compare(commands.map(c => c.args), [["demo-0", "output", "1"], ["demo-0", "output", "1"]])
    }

    function test_route_change_data() {
        return [{tag:"restart", revision:1}, {tag:"switch", changes:{current:"demo-1"}},
                {tag:"output loss", changes:{volume:null}}]
    }
    function test_route_change(data) {
        route(11)
        const button = findChild(panel, "setDefaultOutput")
        verify(!!button && button.visible)
        mousePress(button)
        verify(button.pressed)
        route(data.revision ?? 12, false, data.changes)
        mouseRelease(button)
        compare(commands, [])
        route(13, false, {current:"demo-0", volume:50})
        mouseClick(button)
        compare(commands.length, 1)
        route(data.revision ?? 14, false, data.changes)
        route(15, false, {volume:50})
        accept(0, 100)
        verify(button.visible && button.enabled)
        verify(!findChild(panel, "outputStatus").visible)
    }

    function test_default_error_data() {
        return [{tag:"recovered"}, {tag:"late rejection"}, {tag:"lost output"}, {tag:"other command"}]
    }
    function test_default_error(data) {
        route(11)
        const other = data.tag === "other command"
        mouseClick(other ? mute : findChild(panel, "setDefaultOutput"))
        if (data.tag === "late rejection") route(12, true)
        if (data.tag === "lost output") route(12, false, {volume:null})
        reject(0)
        if (data.tag === "recovered" || other) {
            compare(bridge.lastError, "Command failed")
            route(13, true)
        }
        compare(bridge.lastError, other ? "Command failed" : "")
    }

    function test_output_loss_discards_errors_data() {
        return [{tag: "volume"}, {tag: "mute", mute: true},
                {tag: "late volume", late: true}, {tag: "late mute", mute: true, late: true}]
    }
    function test_output_loss_discards_errors(data) {
        // Losing the output can leave the pair connected and already selected as default.
        route(11, true)
        if (data.mute) mouseClick(mute)
        else keyClick(Qt.Key_Right)
        compare(commands.length, 1)
        if (!data.late) {
            reject(0)
            compare(bridge.lastError, "Command failed")
        }
        snapshot(12, null)
        snapshot(13, 0)
        if (data.late) reject(0)
        check(0, false)
        compare(bridge.lastError, "")
    }

    function test_recovered_output_does_not_hide_preference_failure() {
        route(11)
        bridge.send("language", 2)
        mouseClick(findChild(panel, "setDefaultOutput"))
        reject(1)
        compare(bridge.lastError, "Command failed")
        route(12, true)
        compare(bridge.lastError, "")
        commands[0].reply({isError: true, error: {message: "Could not save settings"}})
        compare(bridge.lastError, "Could not save settings")
        snapshot(13, null)
        compare(bridge.lastError, "Could not save settings")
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
        panel.enabled = false
        slider.value = 25
        compare(slider.value, 50)
        panel.visible = false
        panel.enabled = true
        slider.value = 75
        panel.visible = true
        snapshot(11, null)
        slider.value = 30
        snapshot(12, 80, null)
        verify(!mute.enabled)
        snapshot(13, 80)
        compare(slider.value, 80)
        compare(commands.length, 1)
    }
}
