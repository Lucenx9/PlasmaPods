import QtQuick
import QtTest
import org.kde.plasma.core as PlasmaCore
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "NearbyLid"
    when: windowShown
    width: 335
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Bridge {
        id: events
        property var calls: []
        function watch() {}
        function call(method, args) { calls.push([method, args]) }
    }
    QtObject {
        id: desktop
        property rect screenGeometry: Qt.rect(-1366, 80, 1366, 768)
        property rect availableScreenRect: Qt.rect(0, 0, 1366, 720)
    }
    Pods.LidPopup { id: popup; api: bridge; containment: desktop }
    SignalSpy { id: announcements; target: popup; signalName: "announced" }
    Pods.NearbyReadings { id: offline; api: bridge; width: parent.width }

    function initTestCase() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true, "This test requires the demo service")
    }

    function cleanup() {
        popup.dismiss()
        announcements.clear()
    }

    function test_connection() {
        verify(!popup.visible)
        bridge.send("disconnect", 1)
        tryCompare(bridge, "ready", false)
        bridge.send("connect", 1)
        tryCompare(popup, "visible", true)
        verify(popup.connected)
        checkCardPosition(0, 800)
        // Offscreen accepts coordinates even for OSDs that KWin repositions.
        compare(popup.type, PlasmaCore.Dialog.Notification)
        verify(popup.flags & Qt.WindowDoesNotAcceptFocus)
        verify(popup.flags & Qt.WindowTransparentForInput)
        compare(findChild(popup.mainItem, "bleLevel0").text, bridge.state.device.levels[0] + "%")
        bridge.send("disconnect", 1)
        tryCompare(popup, "visible", false)
        bridge.send("connect", 1)
        tryCompare(bridge, "ready", true)
        try {
            bridge.send("popup", 0)
            tryVerify(() => !bridge.state.popup)
            compare(popup.visible, false)
            bridge.send("disconnect", 1)
            tryCompare(bridge, "ready", false)
            bridge.send("connect", 1)
            tryCompare(bridge, "ready", true)
            wait(200)
            verify(!popup.visible)
        } finally {
            bridge.send("popup", 1)
            tryVerify(() => bridge.state.popup)
        }
    }

    function test_connection_events_data() {
        return [
            {tag: "new", shown: true},
            {tag: "headphones", shown: true, headphones: true},
            {tag: "old", age: 2000},
            {tag: "turned off before Wait", popup: false},
            {tag: "widget just loaded", first: true},
            {tag: "older service", field: false},
            {tag: "not ready", status: "sync"}
        ]
    }

    function test_connection_events(data) {
        const pairs = [{id: "one", name: "One"}, {id: "two", name: "Two"}]
        let model
        function report(connectedAt, levels, current = "one", session = 1, revision = 1) {
            events.state = {
                status: connectedAt === null ? "offline" : data.status ?? "ready",
                current, pairs, popup: data.popup, sessionRevision: session, revision,
                connectedAt: data.field === false ? undefined : connectedAt,
                device: {model, headphones: !!model && !!data.headphones, levels, charging: [false, false, false]}
            }
        }
        try {
            events.calls = []
            events.state = {}
            popup.api = events
            if (!data.first) report(null, [null, null, null])
            const at = Date.now() - (data.age ?? 0)
            report(at, [null, null, null])
            compare(popup.visible, !!data.shown)
            // The answer stops the service from sending its own notification.
            compare(events.calls, data.shown ? [["SetFor", ["one", "connectionShown", String(at)]]] : [])
            if (!data.shown) return
            // Nothing tells Max from earbuds yet.
            verify(!popup.shapeKnown)
            model = {}
            report(at, [null, null, null])
            verify(popup.shapeKnown)
            compare(findChild(popup.mainItem, "bleLevel0").text, "—")
            compare(findChild(popup.mainItem, "bleLevel1") === null, !!data.headphones)
            // The levels can arrive after the connection.
            report(at, [80, 70, 60])
            compare(findChild(popup.mainItem, "bleLevel0").text, "80%")
            report(at, [80, 70, 60], "two")
            verify(!popup.visible)
            // One Wait can hide a disconnect or a restart of the same pair.
            for (const [session, revision] of [[2, 5], [1, 4]]) {
                report(null, [null, null, null])
                const next = Date.now()
                report(next, [80, 70, 60], "one", 1, 5)
                verify(popup.visible)
                report(next, [80, 70, 60], "one", session, revision)
                verify(!popup.visible)
            }
        } finally {
            events.state = {}
            popup.api = bridge
        }
    }

    function checkCardPosition(right, bottom) {
        const card = popup.mainItem.children[0]
        tryVerify(() => popup.x + card.x + card.width === right - 24)
        tryVerify(() => popup.y + card.y + card.height === bottom - 24)
    }

    function test_screen_change_during_connection() {
        const screen = desktop.screenGeometry
        const area = desktop.availableScreenRect
        try {
            popup.reveal(bridge.current, true)
            // Plasma can publish the new screen before its panels are ready.
            desktop.availableScreenRect = Qt.rect(0, 0, 0, 0)
            desktop.screenGeometry = Qt.rect(1366, 0, 1920, 1080)
            checkCardPosition(3286, 1080)
            desktop.availableScreenRect = Qt.rect(48, 0, 1872, 1032)
            checkCardPosition(3286, 1032)
        } finally {
            desktop.screenGeometry = screen
            desktop.availableScreenRect = area
        }
    }

    function test_opened_case_becomes_connected() {
        const original = bridge.state
        const area = desktop.availableScreenRect
        function report(openedAt, connectedAt) {
            bridge.state = {
                status: connectedAt ? "ready" : "offline", current: "one", connectedAt,
                pairs: [{id: "one", name: "One"}],
                nearby: connectedAt ? {} : {one: {openedAt, levels: [10, 20, 30], charging: []}},
                device: {levels: [80, 70, 60], charging: []}
            }
        }
        try {
            report(null, null)
            report(Date.now(), null)
            verify(popup.visible && !popup.connected)
            compare(findChild(popup.mainItem, "bleLevel0").text, "10%")
            checkCardPosition(0, 800)
            report(null, Date.now())
            verify(popup.visible && popup.connected)
            compare(findChild(popup.mainItem, "bleLevel0").text, "80%")
            checkCardPosition(0, 800)
            // Move the panel to the right, with a second panel at the top.
            desktop.availableScreenRect = Qt.rect(0, 32, 1318, 736)
            checkCardPosition(-48, 848)
        } finally {
            desktop.availableScreenRect = area
            bridge.state = original
        }
    }

    function test_long_pair_names_data() {
        return [{tag: "offline"}, {tag: "popup", lid: true}]
    }

    function test_long_pair_names(data) {
        const original = bridge.state
        const name = "AirPods Pro ".repeat(8).trim()
        const pairs = [{id: "one", name}, {id: "two", name}]
        const seen = Date.now() - 60000
        const reading = {seenAt: seen, openedAt: seen, levels: [50, 60, 70], charging: [false, false, false]}
        const view = data.lid ? popup.mainItem : offline
        function render(id) {
            bridge.state = {status: "multiple", pairs, nearby: {[id]: reading}}
            if (data.lid) {
                // Show the cached reading without animating a new lid event.
                popup.pairId = id
                popup.visible = true
                popup.mainItem.children[0].opacity = 1
            }
            waitForRendering(view, 100)
            return grabImage(view)
        }
        try {
            const first = render("one")
            const second = render("two")
            verify(!first.equals(second), "The pair number must remain visible on long names")
        } finally {
            popup.visible = false
            bridge.state = original
        }
    }

    function test_ignore_cached_and_stale_events() {
        const original = bridge.state
        const seen = Date.now()
        function report(opened, language) {
            bridge.state = {
                status: "offline", language,
                pairs: [{id: "test", name: "Pair"}],
                nearby: {test: {levels: [null, 50, null], charging: [false, true, false],
                                seenAt: seen, openedAt: opened}}
            }
        }
        try {
            bridge.state = {}
            report(seen, 1)
            verify(!popup.visible)
            report(seen, 2)
            verify(!popup.visible)
            report(seen - 60000, 2)
            verify(!popup.visible)
            compare(findChild(offline, "bleLevel0").text, "—")
        } finally {
            bridge.state = original
        }
    }

    function test_opt_out_hides_cached_opening() {
        function report(ids, openedAt) {
            events.state = {status: "offline", pairs: [{id: "one", name: "Buds"}], nearby_ids: ids,
                            nearby: {one: {seenAt: Date.now(), openedAt, levels: [50, 60, 70], charging: []}}}
        }
        try {
            events.state = {}
            popup.api = events
            report(["one"], null)
            const opened = Date.now()
            report(["one"], opened)
            verify(popup.visible)
            report([], opened)
            verify(!popup.visible)
            report([], null)
            report([], Date.now())
            verify(!popup.visible)
        } finally {
            events.state = {}
            popup.api = bridge
        }
    }

    function test_open_then_forget() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo && !bridge.headphones)
        bridge.send("proximity", 1)
        tryVerify(() => bridge.state.proximity)
        bridge.send("lidPopup", 1)
        tryVerify(() => bridge.state.lidPopup)
        bridge.send("disconnect", 1)
        tryCompare(bridge, "ready", false)
        try {
            bridge.send("demoLid", 0)
            tryVerify(() => offline.visible && findChild(offline, "bleLevel0") !== null)
            compare(findChild(offline, "bleLevel0").text, "47%")
            const seenAt = bridge.state.nearby[bridge.current].seenAt
            const time = Qt.formatDateTime(new Date(seenAt), "HH:mm:ss")
            verify(bridge.batteryTooltip.startsWith(bridge.translate("Last BLE reading") + " · " + time + "\n"))
            verify(bridge.batteryTooltip.includes("47%"))
            compare(bridge.panelLevel, -1)
            verify(!popup.visible)
            bridge.send("demoLid", 1)
            tryCompare(popup, "visible", true)
            compare(findChild(popup.mainItem, "bleLevel2").text, "68%")
            bridge.send("forget", bridge.current)
            tryCompare(popup, "visible", false)
            tryCompare(offline, "visible", false)
            compare(bridge.batteryTooltip, bridge.translate("Open PlasmaPods"))
        } finally {
            bridge.send("connect", 1)
            tryCompare(bridge, "ready", true)
            if (bridge.state.proximity) bridge.send("proximity", 0)
            tryVerify(() => !bridge.state.proximity)
        }
    }

    function test_connection_announcement() {
        const original = bridge.state
        const pairs = [{id: "one", name: "Work Buds"}, {id: "two", name: "Home Buds"}]
        function report(updates) {
            bridge.state = Object.assign({
                status: "ready", current: "one", name: "Work Buds", language: 1,
                sessionRevision: 1, revision: 1, pairs,
                device: {levels: [80, 70, 60], charging: [false, false, false]}
            }, updates)
        }
        try {
            const now = Date.now()
            report({status: "multiple", current: "", name: ""})
            announcements.clear()
            report({current: "two", name: "Home Buds", language: 2, revision: 2, connectedAt: now - 20})
            tryCompare(announcements, "count", 1)
            compare(announcements.signalArguments[0][0], "Home Buds, Connesse")

            // Switching directly from another ready pair announces the new pair's name.
            report({current: "one", name: "Work Buds", language: 1, sessionRevision: 2, revision: 3, connectedAt: now - 10})
            tryCompare(announcements, "count", 2)
            compare(announcements.signalArguments[1][0], "Work Buds, Connected")

            // A disconnect before the deferred announcement cancels it.
            report({current: "two", name: "Home Buds", sessionRevision: 3, revision: 4, connectedAt: now})
            verify(popup.visible && popup.connected)
            report({status: "offline", current: "two", name: "Home Buds", sessionRevision: 3, revision: 5})
            verify(!popup.visible)
            wait(10)
            compare(announcements.count, 2)
        } finally {
            bridge.state = original
        }
    }
}
