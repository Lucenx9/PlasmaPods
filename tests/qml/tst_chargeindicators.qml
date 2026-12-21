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
    Pods.NearbyLevels { id: nearby; api: bridge; reading: bridge.state.device; y: 225; width: parent.width }

    function test_indicators_data() {
        return [{tag: "ring", view: ring}, {tag: "compact", view: compact}, {tag: "nearby", view: nearby}]
    }

    function test_indicators(data) {
        failOnWarning(/TypeError/)
        const label = findChild(data.view, data.view === nearby ? "bleLevel2" : "reading")
        const bolt = label.parent.children.find(item => item.Accessible.name === bridge.translate("Charging"))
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
