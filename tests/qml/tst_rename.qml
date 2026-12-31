import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "Rename"
    when: windowShown
    visible: true
    width: 335
    height: 562
    property var respond
    property var commands: []
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            test.respond = callback
        }
    }
    Pods.DeviceDetails { id: page; api: bridge; width: test.width }

    function report(name) {
        bridge.state = {status: "ready", current: "demo-0", name}
    }
    function init() {
        bridge.state = {}
        commands = []
        report("Old")
        bridge.lastError = ""
    }
    function test_length_data() {
        return [
            {tag: "accent", valid: "é".repeat(127) + "a"},
            {tag: "emoji", valid: "🎵".repeat(63) + "abc"},
            {tag: "ascii", valid: "a".repeat(255)}
        ]
    }
    function test_length(data) {
        const editor = findChild(page, "nameEditor")
        const save = findChild(page, "rename")
        editor.text = data.valid
        verify(save.enabled)
        editor.text += "a"
        verify(!save.enabled)
    }
    function rename(name) {
        findChild(page, "nameEditor").text = name
        findChild(page, "rename").clicked()
        compare(page.sentName, name)
    }
    function test_failed() {
        rename("Rejected")
        respond({isError: true, error: {message: "Could not send command"}})
        bridge.send("language", 1)
        compare(page.sentName, "")
    }
    function test_retry_after_rejection() {
        const editor = findChild(page, "nameEditor")
        const save = findChild(page, "rename")
        editor.text = " Caffè "
        editor.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Return)
        compare(page.sentName, "Caffè")
        verify(!save.enabled)
        respond({isError: true, error: {message: "Could not send command"}})
        compare(editor.text, " Caffè ")
        verify(save.enabled)
        keyClick(Qt.Key_Return)
        compare(page.sentName, "Caffè")
        respond({isError: false})
        compare(editor.text, "")
    }
    function test_new_draft_survives_reply() {
        const editor = findChild(page, "nameEditor")
        rename("First")
        editor.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_X)
        verify(findChild(page, "rename").enabled)
        // Returning to the submitted text is still a new edit.
        keyClick(Qt.Key_Backspace)
        compare(editor.text, "First")
        respond({isError: false})
        report("First")
        compare(editor.text, "First")
    }
    function test_revert_before_report_data() {
        return [{tag: "pending"}, {tag: "accepted", mouse: true}, {tag: "rejected", reject: true}]
    }
    function test_revert_before_report(data) {
        const editor = findChild(page, "nameEditor")
        const save = findChild(page, "rename")
        editor.forceActiveFocus(Qt.TabFocusReason)
        editor.text = "Old"
        verify(!save.enabled)
        editor.text = "New"
        keyClick(Qt.Key_Return)
        const firstReply = respond
        if (data.tag !== "pending") firstReply({isError: false})
        editor.text = " Old "
        if (data.mouse) {
            waitForRendering(page, 100)
            mouseClick(save)
        } else keyClick(Qt.Key_Return)
        compare(commands, [["demo-0", "rename", "New"], ["demo-0", "rename", "Old"]])
        verify(!save.enabled)
        if (data.tag === "pending") firstReply({isError: false})
        respond({isError: !!data.reject, error: {message: "Could not send command"}})
        if (data.reject) {
            compare(editor.text, " Old ")
            verify(save.enabled, "A rejected reversal can be retried before the first report")
            return
        }
        compare(editor.text, "")
        // A refresh with the original name is not a new alias report.
        bridge.state = Object.assign({}, bridge.state, {muted: true})
        compare(page.sentName, "Old")
        verify(!page.awaitingName)
        report("New")
        compare(page.sentName, "Old")
        verify(page.awaitingName)
        report("Old")
        compare(page.sentName, "")
    }
    function test_reopen_before_report_data() {
        return [{tag:"pending"}, {tag:"accepted"}, {tag:"rejected"}, {tag:"reported"}]
    }
    function test_reopen_before_report(data) {
        const editor = findChild(page, "nameEditor")
        rename("New")
        const firstReply = respond
        if (data.tag === "accepted") firstReply({isError:false})
        page.visible = false
        if (data.tag === "reported") report("New")
        if (data.tag === "rejected") firstReply({isError:true, error:{message:"Could not send command"}})
        page.visible = true
        compare(editor.text, "")
        editor.text = "Old"
        editor.forceActiveFocus()
        keyClick(Qt.Key_Return)
        if (data.tag === "rejected") {
            compare(commands.length, 1)
            compare(page.sentName, "")
            return
        }
        compare(commands[1], ["demo-0", "rename", "Old"])
        if (data.tag === "pending") firstReply({isError:false})
        compare(page.sentName, "Old")
        respond({isError:false})
        report("New")
        report("Old")
        compare(page.sentName, "")
    }
    function test_missing_serial_numbers_data() {
        return [{tag: "error", reply: {isError: true}},
                {tag: "empty", reply: {isError: false, value: "[null,null,null]"}}]
    }
    function test_missing_serial_numbers(data) {
        const unavailable = findChild(page, "serialUnavailable")
        const values = () => findChild(page, "versions").children.filter(cell => cell.objectName === "value")
        const toggle = findChild(page, "serialToggle")
        toggle.clicked()
        respond(data.reply)
        verify(unavailable.visible)
        compare(unavailable.text, bridge.translate("Serial number unavailable"))
        compare(values().map(cell => cell.text), ["—"])
        toggle.clicked()
        verify(!unavailable.visible)
        compare(page.serials.length, 0)
    }
    function test_show_held_while_serial_numbers_arrive() {
        const toggle = findChild(page, "serialToggle")
        toggle.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        respond({value: '["FIXTURE"]'})
        keyPress(Qt.Key_Space)
        verify(toggle.pressed)
        respond({value: JSON.stringify(bridge.state)})
        compare(page.serials, ["FIXTURE"])
        keyRelease(Qt.Key_Space)
        compare(page.serials, ["FIXTURE"])
        mouseClick(toggle)
        compare(page.serials, [])
    }
    function test_serial_numbers_before_pair_snapshot_data() {
        return [{tag: "same"}, {tag: "switched", switched: true}, {tag: "closed", closed: true},
                {tag: "invalid", invalid: true}, {tag: "skipped pair change", revision: 2}]
    }
    function test_serial_numbers_before_pair_snapshot(data) {
        const toggle = findChild(page, "serialToggle")
        toggle.clicked()
        respond({value: '["FIXTURE"]'})
        compare(page.serials.length, 0)
        compare(commands[1], [""])
        if (data.closed) {
            page.visible = false
            page.visible = true
        }
        const snapshot = {status: "ready", current: data.switched ? "demo-1" : "demo-0", revision: data.revision}
        respond({value: data.invalid ? "" : JSON.stringify(snapshot)})
        const stale = data.switched || data.invalid || data.revision
        compare(page.serials, data.closed ? [] : stale ? [null] : ["FIXTURE"])
    }
    function test_serial_numbers_across_session_revisions_data() {
        return [{tag: "volume", session: 4, valid: true}, {tag: "reconnect", session: 8},
                {tag: "restart", session: 4, revision: 1}, {tag: "downgrade"}]
    }
    function test_serial_numbers_across_session_revisions(data) {
        bridge.state = Object.assign({}, bridge.state, {revision: 7, sessionRevision: 4})
        findChild(page, "serialToggle").clicked()
        respond({value: '["FIXTURE"]'})
        respond({value: JSON.stringify({status: "ready", current: "demo-0",
                revision: data.revision ?? 9, sessionRevision: data.session})})
        compare(page.serials, data.valid ? ["FIXTURE"] : [null])
    }
    function test_reopen_ignores_late_serial_numbers() {
        findChild(page, "serialToggle").clicked()
        const serialReply = respond
        rename("New")
        page.visible = false
        page.visible = true
        serialReply({isError:false, value:'["DEMO123"]'})
        compare(commands, [[], ["demo-0", "rename", "New"]])
        compare(page.serials.length, 0)
        compare(page.sentName, "New")
    }
    function test_pair_change_during_rename_data() {
        return [{tag: "switch"}, {tag: "reconnect"}, {tag: "coalesced"}, {tag: "restart"}]
    }
    function test_pair_change_during_rename(data) {
        bridge.state = Object.assign({}, bridge.state, {revision: 42, sessionRevision: 1})
        rename("First")
        if (data.tag === "reconnect") {
            page.visible = false
            bridge.state = Object.assign({}, bridge.state, {status: "offline", revision: 43})
            bridge.state = Object.assign({}, bridge.state, {status: "ready", revision: 44})
            page.visible = true
        } else if (data.tag === "coalesced") {
            bridge.state = Object.assign({}, bridge.state, {status: "ready", revision: 44, sessionRevision: 43})
        } else if (data.tag === "restart") bridge.state = Object.assign({}, bridge.state, {revision: 1})
        else bridge.state = {status: "ready", current: "demo-1", name: "Other", revision: 43}
        const editor = findChild(page, "nameEditor")
        compare(editor.text, "")
        compare(page.sentName, "")
        editor.text = "First"
        verify(findChild(page, "rename").enabled)
        respond({isError: false})
        compare(editor.text, "First")
    }
    function test_retry_without_a_name_report() {
        const editor = findChild(page, "nameEditor")
        editor.forceActiveFocus(Qt.TabFocusReason)
        editor.text = "New"
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Return)
        compare(commands.length, 1)
        respond({isError: false})
        editor.text = "New"
        keyClick(Qt.Key_Return)
        compare(commands.length, 2)
        respond({isError: false})
        report("New")
        compare(page.sentName, "")
    }
    function test_rejected_reversal_keeps_first_request_pending() {
        const editor = findChild(page, "nameEditor")
        editor.forceActiveFocus(Qt.TabFocusReason)
        rename("New")
        const firstReply = respond
        editor.text = "Old"
        keyClick(Qt.Key_Return)
        compare(commands.length, 2)
        respond({isError: true, error: {message: "Could not send command"}})
        editor.text = "New"
        keyClick(Qt.Key_Return)
        compare(commands.length, 2)
        firstReply({isError: false})
        compare(editor.text, "New")
    }
    function test_repeated_name_before_reports() {
        const editor = findChild(page, "nameEditor")
        editor.forceActiveFocus(Qt.TabFocusReason)
        for (const name of ["New", "Old", "New"]) {
            editor.text = name
            keyClick(Qt.Key_Return)
            respond({isError: false})
        }
        compare(commands.length, 3)
        report("New")
        verify(!page.awaitingName)
        report("Old")
        verify(page.awaitingName)
        compare(page.sentName, "New")
        report("New")
        compare(page.sentName, "")
    }
    function test_reverted_name_skipped_by_wait_data() {
        return [
            {tag: "reply first", revision: 13, intermediate: true},
            {tag: "wait first", revision: 13, late: true},
            {tag: "newer rename after Wait", revision: 13, late: true, newer: "after"},
            {tag: "newer rename before Wait", revision: 13, newer: "before"},
            {tag: "Wait before both replies", revision: 13, late: true, newer: "before"},
            {tag: "second reversal rejected", revision: 13, newer: "before", repeat: true},
            {tag: "old snapshot", revision: 11, pending: true},
            {tag: "old snapshot first", revision: 11, late: true, pending: true},
            {tag: "legacy", reply: "ok"}
        ]
    }
    function test_reverted_name_skipped_by_wait(data) {
        rename("New")
        respond({value: "11"})
        rename("Old")
        const reverted = respond
        if (!data.late) respond({value: data.reply ?? "12"})
        if (data.intermediate) bridge.state = Object.assign({}, bridge.state, {revision: 12})
        verify(!page.awaitingName)
        if (data.newer === "before") rename("Third")
        const third = respond
        if (data.repeat) rename("Old")
        bridge.state = Object.assign({}, bridge.state, {revision: data.revision, name: "Changed elsewhere"})
        if (data.newer) {
            if (data.newer === "after") rename("Third")
            if (data.late) reverted({value: "12"})
            const rejection = {isError: true, error: {message: "Could not send command"}}
            if (data.repeat) respond(rejection)
            compare(page.sentName, "Third")
            if (data.newer === "before") third(rejection)
            else respond(rejection)
            const editor = findChild(page, "nameEditor")
            compare(editor.text, data.repeat ? "Old" : "Third")
            editor.text = page.reportedName
            verify(!findChild(page, "rename").enabled)
        } else if (data.late) respond({value: "12"})
        compare(page.awaitingName, !!data.pending)
        if (data.pending) bridge.state = Object.assign({}, bridge.state, {revision: 13, name: "Old"})
        compare(page.sentName, "")
    }
    function test_confirmed() {
        const editor = findChild(page, "nameEditor")
        editor.text = "a".repeat(256)
        const feedback = page.children.find(item => item.visible && item.text === bridge.translate("Invalid AirPods name"))
        verify(!!feedback)
        rename("Accepted")
        verify(!feedback.visible, feedback.text)
        respond({isError: false})
        verify(!feedback.visible, feedback.text)
        compare(page.sentName, "Accepted")
        report("Accepted")
        compare(editor.placeholderText, "Accepted")
        report("Changed elsewhere")
        compare(editor.placeholderText, "Changed elsewhere")
        compare(page.sentName, "")
    }
    function test_late_failure() {
        rename("First")
        const previous = respond
        rename("Second")
        previous({isError: true, error: {message: "Could not send command"}})
        compare(page.sentName, "Second")
    }
}
