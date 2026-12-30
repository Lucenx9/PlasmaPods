import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "ChargeIndicators"
    visible: true
    when: windowShown
    width: 335
    height: 300

    Pods.Bridge {
        id: bridge
        function watch() {}
    }
    Pods.Charge { id: ring; api: bridge; device: bridge.state.device; slot: 2; width: 100 }
    Pods.Charge { id: compact; api: bridge; device: bridge.state.device; slot: 2; compact: true; y: 160; width: parent.width }
    // The case and connection cards have 264 px for all three readings.
    Pods.NearbyLevels { id: nearby; api: bridge; reading: bridge.state.device; y: 225; width: 264 }
    SignalSpy { id: levelChanges; signalName: "levelChanged" }

    function test_ring_ignores_unchanged_levels() {
        const canvas = findChild(ring, "art2").parent.children.find(item => item instanceof Canvas)
        bridge.state = {device: {levels: [86, 92, 64]}}
        levelChanges.target = canvas
        verify(levelChanges.valid)
        levelChanges.clear()

        for (let volume = 20; volume < 70; ++volume)
            bridge.state = {volume, device: {levels: [volume, 92, 64]}}
        compare(levelChanges.count, 0)

        function check(device, level, changes) {
            levelChanges.clear()
            bridge.state = {device}
            compare(ring.level, level)
            compare(canvas.level, level ?? -1)
            compare(levelChanges.count, changes)
        }
        for (const level of [19, 20, 0, null, 0, 100])
            check({levels: [86, 92, level]}, level, 1)
        check(null, null, 1)
        check({levels: []}, null, 0)
        check({levels: [86, 92, 100]}, 100, 1)
    }

    function test_charging_keeps_nearby_percentages_in_place() {
        const levels = [0, 90, 100]
        function centers(charging) {
            bridge.state = {device: {levels, charging}}
            verify(waitForPolish(nearby.Window.window))
            return levels.map((_, index) => {
                const label = findChild(nearby, "bleLevel" + index)
                return label.mapToItem(nearby, label.width / 2, 0).x
            })
        }

        const resting = centers([])
        for (const charging of [[false, true, false], [true, true, true], []]) {
            const current = centers(charging)
            for (let i = 0; i < levels.length; i++)
                fuzzyCompare(current[i], resting[i], 1, levels[i] + "%")
        }
    }

    function test_indicators_data() {
        return [{tag: "ring", view: ring}, {tag: "compact", view: compact}, {tag: "nearby", view: nearby}]
    }

    function test_indicators(data) {
        failOnWarning(/TypeError/)
        const label = findChild(data.view, data.view === nearby ? "bleLevel2" : "reading")
        const bolt = data.view === nearby
            ? label.parent.children.find(item => item.Accessible.name === bridge.translate("Charging"))
            : findChild(data.view, "chargingBolt")
        compare(bolt.Accessible.name, bridge.translate("Charging"))
        const status = findChild(data.view, "optimizedStatus")
        function check(device, text, charging, optimized = false) {
            bridge.state = {device}
            verify(label.visible)
            compare(label.text, text)
            compare(bolt.visible, charging)
            if (data.view !== nearby)
                compare(status.visible ? status.text : "", optimized ? bridge.translate("Optimized") : "")
        }

        check({levels: [null, null, 0], charging: [false, false, true]}, "0%", true)
        check({levels: [null, null, 80], charging: [], optimized: [false, false, true]}, "80%", false, true)
        check({levels: [0, 80, null], charging: [true, false, true], optimized: [false, true, true]}, "—", false)
        if (data.view !== nearby)
            compare(status.visible, data.view === ring, "Only the ring keeps space for the other AirPod's status")
        check({levels: [0, 80], charging: [true, false, true]}, "—", false)
        check({levels: [0, 80, 60]}, "60%", false)
        check({}, "—", false)
    }

    function test_missing_level_does_not_reserve_an_optimized_row() {
        bridge.state = {device: {levels: [0, 80, null], charging: [], optimized: [false, false, true]}}
        for (const view of [ring, compact])
            verify(!findChild(view, "optimizedStatus").visible)
    }
}
