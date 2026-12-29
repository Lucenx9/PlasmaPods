import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "ListeningMode"
    when: windowShown
    width: 380
    height: 300
    visible: true
    property var commands
    property var reply

    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            test.reply = callback
        }
    }
    Pods.Listening { id: page; api: bridge; width: parent.width }
    Pods.QuickAction { id: anc; api: bridge; title: "Noise Cancellation"; mode: 2 }

    function snapshot(revision, mode, edit, current = "a") {
        const model = {controls: ["mode", "level"]}
        const settings = mode ? {mode} : {}
        const pendingEdits = edit ? {mode: edit} : {}
        bridge.state = {status: "ready", current, revision, modes: [1,2,3,4], savedControls: {mode: 4},
                        device: {model, settings, pendingEdits}}
    }

    function init() {
        commands = []
        snapshot(10, 3)
        waitForRendering(page, 150)
    }
    function cleanup() { bridge.state = {} }

    function checkMode(value, waiting) {
        for (const mode of [1,2,3,4]) {
            const button = findChild(page, "mode" + mode)
            compare(button.Accessible.checked, mode === value, button.objectName)
            // Qt copies this value to Accessible when a screen reader starts later.
            compare(button.checked, mode === value, button.objectName)
            compare(button.enabled, !waiting)
        }
        compare(anc.checked, value === 2)
        compare(anc.enabled, !waiting)
        const status = findChild(page, "modeStatus")
        compare(status.visible, waiting)
        if (waiting) compare(status.text, bridge.translate("Waiting for AirPods…"))
    }

    function choose() {
        mouseClick(findChild(page, "mode2"))
        compare(commands, [["a", "remember.mode", "2"]])
        checkMode(2, true)
    }

    function test_accessible_choice() {
        // AT-SPI announces the checked state of radio buttons, never of plain buttons.
        for (const mode of [1,2,3,4])
            compare(findChild(page, "mode" + mode).Accessible.role, Accessible.RadioButton)
        findChild(page, "mode2").Accessible.toggleAction()
        compare(commands, [["a", "remember.mode", "2"]])
        checkMode(2, true)
        findChild(page, "mode1").Accessible.toggleAction()
        compare(commands.length, 1)
    }

    function test_wait_at_large_text_size() {
        const status = findChild(page, "modeStatus")
        const title = status.parent.children.find(item => item.text === bridge.translate("Noise Control"))
        const message = bridge.translate("Waiting for AirPods…")
        const pixels = status.font.pixelSize
        try {
            // The narrowest panel leaves 303 pixels between its margins.
            width = 303
            title.font.pixelSize = status.font.pixelSize = 21
            verify(waitForPolish(page.Window.window))
            const height = status.parent.height
            choose()
            verify(waitForPolish(page.Window.window))
            verify(!title.visible)
            compare(status.parent.height, height)
            compare(status.lineCount, 1)
            compare(status.Accessible.name, title.text + " · " + message)
        } finally {
            title.font.pixelSize = status.font.pixelSize = pixels
            width = 380
        }
    }

    function test_reply_first() {
        choose()
        reply({value: "12"})
        snapshot(11, 3)
        checkMode(2, true)
        snapshot(12, 2)
        checkMode(2, false)
    }

    function test_snapshot_first() {
        anc.trigger()
        snapshot(13, 1)
        checkMode(2, true)
        reply({value: "12"})
        checkMode(1, false)
    }

    function test_rejected() {
        choose()
        reply({isError: true, error: {message: "Command unavailable"}})
        checkMode(3, false)
    }

    function test_missing_reading_and_reconnect() {
        snapshot(11)
        checkMode(0, false)
        snapshot(12, undefined, {value: 2, state: "sent"})
        checkMode(2, true)
        snapshot(13, undefined, {value: 2, state: "unconfirmed"})
        checkMode(2, false)
        bridge.state = {status: "sync", current: "a", revision: 14}
        snapshot(15, 3)
        checkMode(3, false)
        compare(commands.length, 0)
    }

    function test_reset_data() {
        return [{tag: "pair"}, {tag: "reconnect"}, {tag: "coalesced"}, {tag: "restart"}, {tag: "downgrade"}]
    }
    function test_reset(data) {
        if (data.tag === "coalesced") bridge.state = Object.assign({}, bridge.state, {sessionRevision: 1})
        choose()
        if (data.tag === "reconnect") bridge.state = {status: "offline", current: "a", revision: 11}
        const revision = data.tag === "restart" ? 1 : data.tag === "downgrade" ? undefined : 12
        if (data.tag === "coalesced") {
            const model = {controls: ["mode", "level"]}
            bridge.state = {status: "ready", current: "a", revision, sessionRevision: 11,
                            modes: [1,2,3,4], savedControls: {mode: 4},
                            device: {model, settings: {mode: 4}, pendingEdits: {}}}
        } else {
            snapshot(revision, 4, undefined, data.tag === "pair" ? "b" : "a")
        }
        reply({value: "15"})
        checkMode(4, false)
    }

    function test_older_service() {
        const device = {model: {controls: ["mode", "level"]}, settings: {mode: 3}}
        bridge.state = {status: "ready", current: "a", modes: [1,2,3,4], savedControls: {}, device}
        choose()
        bridge.state = Object.assign({}, bridge.state, {pending: 2})
        reply({value: "ok"})
        checkMode(2, true)
        bridge.state = Object.assign({}, bridge.state, {pending: null})
        checkMode(3, false)
    }

    function test_revision_before_mode_edits() {
        choose()
        reply({value: "11"})
        // Services with revisions may still publish mode separately from other edits.
        bridge.state = Object.assign({}, bridge.state, {revision: 11, pending: 2})
        checkMode(2, true)
        snapshot(12, 2)
        checkMode(2, false)
    }

    function test_tray_retries_unconfirmed_mode() {
        snapshot(11, 3, {value: 2, state: "unconfirmed"})
        bridge.state = Object.assign({}, bridge.state, {pending: 3})
        checkMode(2, false)
        anc.trigger()
        compare(commands, [["a", "remember.mode", "2"]])
        checkMode(2, true)
        reply({value: "12"})
        snapshot(12, 2)
        anc.trigger()
        compare(commands.length, 1)
        checkMode(2, false)
    }
}
