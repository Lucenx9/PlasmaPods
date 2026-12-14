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
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) { test.respond = callback }
    }
    Pods.DeviceDetails { id: page; api: bridge; width: test.width }

    function report(name) {
        bridge.state = {status: "ready", current: "demo-0", name}
    }
    function init() {
        page.clear()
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
    function test_pair_change_during_rename() {
        rename("First")
        bridge.state = {status: "ready", current: "demo-1", name: "Other"}
        const editor = findChild(page, "nameEditor")
        compare(editor.text, "")
        editor.text = "First"
        verify(findChild(page, "rename").enabled)
        respond({isError: false})
        compare(editor.text, "First")
    }
    function test_confirmed() {
        rename("Accepted")
        respond({isError: false})
        compare(page.sentName, "Accepted")
        report("Accepted")
        report("Changed elsewhere")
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
