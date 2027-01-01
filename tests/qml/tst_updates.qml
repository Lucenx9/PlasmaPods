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
    property var statusReply
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.requests.push(method)
            if (test.info === null && method === "UpdateStatus") {
                test.statusReply = callback
                return
            }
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
        statusReply = null
        panel.preferences = false
        bridge.state = {}
    }
    function test_disconnected() {
        bridge.state = {status:"offline", language:2}
        const button = item("offlineUpdates")
        verify(button.visible)
        button.clicked()
        compare(requests, ["UpdateStatus"])
        verify(item("checkUpdates").visible)
        item("preferences").clicked()
        verify(button.visible && !panel.preferences)
    }
    function test_disconnected_keyboard() {
        bridge.state = {status:"offline", pairs:[{id:"one", name:"Buds"}]}
        const row = item("offlinePair0")
        verify(row.visible)
        const button = item("offlineUpdates")
        const back = item("preferences")
        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        verify(item("checkUpdates").visible)
        verify(back.visualFocus)
        keyClick(Qt.Key_Space)
        verify(!panel.preferences)
        verify(button.visualFocus)
        verify(item("offlinePair0") === row, "Back should reuse the offline row")
    }
    function test_check_while_service_unavailable() {
        item("openUpdates").clicked()
        const button = item("checkUpdates")
        tryVerify(() => button.visible && button.enabled)
        waitForRendering(panel, 250)
        const original = bridge.state
        bridge.resetWatch()
        mouseClick(button)
        compare(requests, ["UpdateStatus"])
        verify(!button.enabled)
        bridge.state = original
        tryVerify(() => button.visible && button.enabled)
        mouseClick(button)
        compare(requests, ["UpdateStatus", "UpdateStatus", "CheckUpdates"])
    }
    function test_old_status_during_service_gap() {
        info.update.automatic = true
        item("openUpdates").clicked()
        const previous = info
        const original = bridge.state
        const poll = item("updatePoll")
        info = null
        poll.triggered()
        bridge.resetWatch()
        verify(!poll.running)
        statusReply({value: JSON.stringify(previous)})
        verify(!poll.running)
        verify(!item("checkUpdates").enabled)
        info = {method: "system", version: "2.0.0"}
        bridge.state = original
        verify(!item("checkUpdates").visible)
        verify(item("installedVersion").text.includes(info.version))
    }

    function test_restart_between_status_reports_data() {
        return [{tag: "restart", revision: 1}, {tag: "downgrade"}, {tag: "checking", revision: 1, checking: true}]
    }
    function test_restart_between_status_reports(data) {
        if (data.checking) info.update.status = "checking"
        bridge.state = Object.assign({}, bridge.state, {revision: 42})
        item("openUpdates").clicked()
        const poll = item("updatePoll")
        compare(poll.running, !!data.checking)
        verify(item("installedVersion").text.includes(info.version))
        bridge.state = Object.assign({}, bridge.state, {revision: 43})
        compare(requests, ["UpdateStatus"])
        info = null
        bridge.state = Object.assign({}, bridge.state, {revision: data.revision})
        verify(!item("checkUpdates").enabled)
        info = {method: "system", version: data.revision ? "2.0.0" : "1.1.0"}
        statusReply({value: JSON.stringify(info)})
        compare(item("installedVersion").text, bridge.translate("Version") + " " + info.version)
        verify(!item("checkUpdates").visible)
        verify(!poll.running)
        compare(requests, ["UpdateStatus", "UpdateStatus"])
    }

    function test_automatic_check_while_open() {
        info.update.automatic = true
        item("openUpdates").clicked()
        const poll = item("updatePoll")
        verify(poll.running)
        info.update.status = "failed"
        poll.triggered()
        compare(item("updateStatus").text, bridge.translate("The last update check failed."))
        panel.preferences = false
        verify(!poll.running)
    }

    function test_manual_rejection_keeps_automatic_poll() {
        info.update.automatic = true
        item("openUpdates").clicked()
        reject = true
        item("checkUpdates").clicked()
        compare(requests, ["UpdateStatus", "CheckUpdates"])
        compare(item("updateStatus").text, bridge.translate("Could not check for updates."))
        const poll = item("updatePoll")
        verify(poll.running)
        reject = false
        poll.triggered()
        compare(requests, ["UpdateStatus", "CheckUpdates", "UpdateStatus"])
        compare(item("updateStatus").text, bridge.translate("PlasmaPods is up to date."))
    }

    function test_missing_status_on_open() {
        const original = info
        info = {method: "user", update: null}
        item("openUpdates").clicked()
        const poll = item("updatePoll")
        verify(poll.running)
        info = original
        poll.triggered()
        compare(item("updateStatus").text, bridge.translate("PlasmaPods is up to date."))
        verify(!poll.running)
    }

    function test_long_version_fits() {
        info.version = "0.1.0-beta.9+custom.build.extralong.nightly.0001"
        item("openUpdates").clicked()
        verify(waitForPolish(panel.Window.window))
        const version = item("installedVersion")
        verify(version.lineCount > 1 && version.paintedWidth <= version.width + 1)
        verify(version.paintedHeight <= version.height)
        const button = item("checkUpdates")
        verify(button.mapToItem(panel, button.width, 0).x <= panel.width)
    }

    function test_manual_check() {
        item("openUpdates").clicked()
        compare(requests, ["UpdateStatus"])
        verify(item("installedVersion").text.includes(info.version))
        compare(item("lastCheck").Accessible.name, "Ultimo controllo " + info.update.last)
        compare(item("automaticUpdates").Accessible.name, "Aggiornamenti automatici Disattivati")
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
    function test_check_held_across_restart_data() {
        const data = []
        for (const key of [false, true])
            for (const restart of ["gap", "returned", "revision"])
                data.push({tag: restart + (key ? " key" : " mouse"), restart, key})
        return data
    }
    function test_check_held_across_restart(data) {
        const original = Object.assign({}, bridge.state, {revision: 42})
        bridge.state = original
        item("openUpdates").clicked()
        const button = item("checkUpdates")
        tryVerify(() => button.visible && button.enabled)
        waitForRendering(panel, 250)
        button.forceActiveFocus(Qt.TabFocusReason)
        if (data.key) keyPress(Qt.Key_Space)
        else mousePress(button)
        verify(button.pressed)
        if (data.restart !== "revision") bridge.resetWatch()
        if (data.restart !== "gap") bridge.state = Object.assign({}, original, {revision: 1})
        // A held Space repeats its press after the restart.
        if (data.key) {
            keyPress(Qt.Key_Space)
            keyRelease(Qt.Key_Space)
        } else mouseRelease(button)
        verify(!requests.includes("CheckUpdates"))
        bridge.state = Object.assign({}, original, {revision: 1})
        tryVerify(() => button.visible && button.enabled)
        mouseClick(button)
        compare(requests.filter(method => method === "CheckUpdates").length, 1)
    }
    function test_check_held_while_airpods_disconnect() {
        bridge.state = Object.assign({}, bridge.state, {revision: 42})
        item("openUpdates").clicked()
        const button = item("checkUpdates")
        tryVerify(() => button.visible && button.enabled)
        waitForRendering(panel, 250)
        mousePress(button)
        bridge.state = {status: "offline", language: 2, revision: 43}
        mouseRelease(button)
        compare(requests, ["UpdateStatus", "CheckUpdates"])
    }
    function test_modes_data() {
        return [
            {tag: "system", message: "Updates are managed by your package manager."},
            {tag: "demo", message: "Updates are disabled in demo mode."},
            {tag: "source", message: "Rebuild from source to update PlasmaPods."}
        ]
    }
    function test_modes(data) {
        info = {method:data.tag, version:"1.0.0"}
        item("openUpdates").clicked()
        verify(!item("checkUpdates").visible)
        verify(!item("automaticUpdates").visible)
        verify(item("installedVersion").text.includes("1.0.0"))
        compare(item("updateStatus").text, bridge.translate(data.message))
    }
    function test_retry() {
        info.update = {status:"retry", automatic:true}
        item("openUpdates").clicked()
        verify(!item("checkUpdates").enabled)
        compare(item("automaticUpdates").text, "Attivi")
        verify(item("updateStatus").text.includes("Riproverò"))
    }
    function test_restart_during_check_data() {
        return [
            {tag:"settings"},
            {tag:"disconnected", offline:true},
            {tag:"reconnect", offline:true, reconnect:true},
            {tag:"transient", keepService:true},
            {tag:"status unavailable", keepService:true, missing:true}
        ]
    }
    function test_restart_during_check(data) {
        if (data.offline) {
            bridge.state = {status:"offline", language:2}
            item("offlineUpdates").clicked()
        } else {
            item("openUpdates").clicked()
        }
        const original = bridge.state
        const button = item("checkUpdates")
        const poll = item("updatePoll")
        button.clicked()
        verify(poll.running)
        if (!data.keepService) bridge.resetWatch()
        verify(button.visible && !button.enabled)
        compare(poll.running, !!data.keepService)
        if (data.keepService) {
            reject = !data.missing
            info = data.missing ? {method:"user", version:"1.2.3-beta.2", update:null} : undefined
            poll.triggered()
            compare(requests, ["UpdateStatus", "CheckUpdates", "UpdateStatus"])
            verify(button.visible && !button.enabled && poll.running)
            reject = false
        }
        info = {method:"user", version:"1.2.3", update:{status:"updated"}}
        if (data.keepService) poll.triggered()
        else if (data.reconnect) {
            bridge.state = {status:"starting"}
            bridge.state = {status:"ready", current:"one", device:{}}
        } else bridge.state = original
        verify(button.visible && button.enabled && !poll.running)
        compare(item("installedVersion").text, bridge.translate("Version") + " " + info.version)
        compare(item("updateStatus").text, bridge.translate("Updated. Log out and back in to reload the widget."))
    }
    function test_rejected_check_then_downgrade() {
        const original = bridge.state
        bridge.state = Object.assign({}, original, {revision: 42})
        item("openUpdates").clicked()
        reject = true
        item("checkUpdates").clicked()
        const status = item("updateStatus")
        compare(status.text, bridge.translate("Could not check for updates."))

        info = null
        bridge.state = original
        compare(status.text, bridge.translate("Update status unavailable."))
        statusReply({isError: true})
        compare(status.text, bridge.translate("Update status unavailable."))
    }
    function test_rejected_check() {
        item("openUpdates").clicked()
        reject = true
        item("checkUpdates").clicked()
        verify(item("checkUpdates").enabled)
        verify(item("updateStatus").text.includes("Impossibile"))

        const original = bridge.state
        bridge.resetWatch()
        reject = false
        info = {method:"user", version:"1.2.3", update:{status:"updated"}}
        bridge.state = original
        compare(item("installedVersion").text, bridge.translate("Version") + " " + info.version)
        compare(item("updateStatus").text, bridge.translate("Updated. Log out and back in to reload the widget."))
        bridge.storeWidget = true
        compare(item("updateStatus").text, "Servizio aggiornato.")
        bridge.storeWidget = false
    }
}
