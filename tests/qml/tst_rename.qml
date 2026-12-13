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
