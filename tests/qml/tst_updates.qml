import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "Updates"
    when: windowShown
    width: 335
    height: 562
    visible: true
    property var info
    property var requests
    property bool reject: false
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.requests.push(method)
            callback({isError: test.reject, value: JSON.stringify(test.info)})
        }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    function item(name) { return findChild(panel, name) }
    function init() {
        requests = []
        reject = false
        info = {version:"1.2.3-beta.1", method:"user",
                update:{status:"current", automatic:false, last:"2026-07-14 08:40"}}
        bridge.state = {status:"ready", language:2, device:{}, current:"one"}
        panel.preferences = true
        compare(requests, [])
    }
    function cleanup() {
        panel.preferences = false
        bridge.state = {}
    }
    function test_disconnected() {
        bridge.state = {status:"offline", language:2}
        const button = item("offlineUpdates")
        verify(button.visible)
        button.checked = true
        compare(requests, ["UpdateStatus"])
        verify(findChild(button.parent, "checkUpdates").visible)
        bridge.state = {status:"ready", current:"one", device:{}}
        verify(!button.checked)
    }
    function test_manual_check() {
        item("openUpdates").clicked()
        compare(requests, ["UpdateStatus"])
        verify(item("installedVersion").text.includes(info.version))
        verify(item("lastCheck").text.includes(info.update.last))
        verify(item("automaticUpdates").text.includes("disattivati"))
        compare(item("updateStatus").text, "PlasmaPods è aggiornato.")
        const button = item("checkUpdates")
        compare(button.text, "Controlla aggiornamenti")
        tryVerify(() => button.visible && button.enabled)
        waitForRendering(panel, 250)
        mouseClick(button)
        verify(!button.enabled)
        compare(requests, ["UpdateStatus", "CheckUpdates"])
        info.update.status = "failed"
        tryCompare(button, "enabled", true, 3500)
        verify(item("updateStatus").text.includes("non è riuscito"))
    }
    function test_modes_data() {
        return ["system","demo","source"].map(method => ({tag:method, method}))
    }
    function test_modes(data) {
        info = {method:data.method, version:"1.0.0"}
        item("openUpdates").clicked()
        verify(!item("checkUpdates").visible)
        verify(!item("automaticUpdates").visible)
        verify(item("installedVersion").text.includes("1.0.0"))
        verify(item("updateStatus").text.length > 0)
    }
    function test_retry() {
        info.update = {status:"retry", automatic:true}
        item("openUpdates").clicked()
        verify(!item("checkUpdates").enabled)
        verify(item("automaticUpdates").text.includes("attivi"))
        verify(item("updateStatus").text.includes("Rete"))
    }
    function test_rejected_check() {
        item("openUpdates").clicked()
        reject = true
        item("checkUpdates").clicked()
        verify(item("checkUpdates").enabled)
        verify(item("updateStatus").text.includes("Impossibile"))
    }
}
