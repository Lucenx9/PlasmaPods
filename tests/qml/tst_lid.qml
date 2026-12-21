import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "NearbyLid"
    when: windowShown
    width: 335
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.LidPopup { id: popup; api: bridge }
    Pods.NearbyReadings { id: offline; api: bridge; width: parent.width }

    function test_long_pair_names_data() {
        return [{tag: "offline"}, {tag: "popup", lid: true}]
    }

    function test_long_pair_names(data) {
        tryCompare(bridge, "ready", true)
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
        tryCompare(bridge, "ready", true)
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
}
