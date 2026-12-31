import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "Charge"
    visible: true
    when: windowShown
    width: 295
    height: 600
    Pods.Bridge { id: bridge }
    Pods.History { id: log; api: bridge; width: parent.width; z: 1 }
    Pods.Hardware { id: hardware; api: bridge; width: parent.width }
    Pods.Charge { id: ring; api: bridge; slot: 0; device: bridge.state.device; width: 90; y: 120 }
    Pods.DeviceDetails { id: details; api: bridge; width: parent.width; y: 280 }

    function initTestCase() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true, "This test requires the demo service")
    }

    function test_history_consent_and_erasure_are_per_pair() {
        verify(!bridge.state.history_enabled)
        mouseClick(findChild(log, "history"))
        tryVerify(() => bridge.state.history_enabled === true, 1000)
        compare(bridge.state.history.samples.length, 1)
        compare(bridge.state.history.samples[0].levels, [86, 92, 64])
        compare(bridge.state.history.minutes[0], null)
        bridge.send("select", "demo-1")
        tryCompare(bridge, "current", "demo-1")
        verify(!bridge.state.history_enabled)
        compare(bridge.state.history.samples.length, 0)
        bridge.send("select", "demo-0")
        tryCompare(bridge, "current", "demo-0")
        verify(bridge.state.history_enabled)
        verify(bridge.state.history.samples.length > 0)
        mouseClick(findChild(log, "clearHistory"))
        const dialog = findChild(log, "confirmHistory")
        tryCompare(dialog, "opened", true)
        verify(bridge.state.history.samples.length > 0)
        mouseClick(findChild(dialog, "eraseHistory"))
        tryCompare(dialog, "visible", false)
        tryVerify(() => bridge.state.history.samples.length === 0)
        verify(bridge.state.history_enabled)
        mouseClick(findChild(log, "history"))
        tryVerify(() => !bridge.state.history_enabled)
    }

    function test_history_estimates_are_per_bud() {
        const original = bridge.state
        const history = {
            samples: [{ at: 1800000000, levels: [80, 40, null] }],
            minutes: [240, null], consumption: [20, null]
        }
        try {
            for (const language of [1, 2]) {
                bridge.state = Object.assign({}, original, { language, history_enabled: true, history })
                waitForRendering(log, 100)
                const left = findChild(log, "runtime0")
                compare(left.text.replace(/\s/g, " "), "≈ 4 h")
                compare(findChild(log, "runtime1").text, "—")
                compare(findChild(log, "usage0").text, "20%/h")
                verify(left.mapToItem(log, left.width, 0).x <= log.width + 1)
            }
        } finally {
            bridge.state = original
        }
    }

    function test_optimized_charge_requires_a_confirmed_setting() {
        const original = bridge.state
        const device = {
            model: { controls: ["optimized"] }, levels: [80], charging: [false], optimized: [true],
            firmware: "61." + "1234567890".repeat(8), extra_firmware: ["FW2", "1.0", "9441861"], settings: {}
        }
        try {
            bridge.state = { status: "ready", device }
            const toggle = findChild(hardware, "optimized")
            verify(!!toggle)
            verify(!toggle.visible)
            for (const language of [1, 2]) {
                bridge.state = { status: "ready", language, device: Object.assign({}, device, {
                    settings: { optimized: 1 }, pendingEdits: { optimized: { value: 0, state: "sent" } }
                }) }
                waitForRendering(ring, 100)
                verify(toggle.visible)
                verify(!toggle.enabledValue)
                compare(toggle.text, bridge.translate("Optimized charge limit"))
                compare(findChild(ring, "optimizedStatus").text, language === 2 ? "Ottimizzata" : "Optimized")
                compare(ring.level, 80)
                // Values share one column so the firmware table reads down a single edge.
                const versions = findChild(details, "versions")
                verify(waitForPolish(versions.Window.window))
                const values = versions.children.filter(cell => cell.objectName === "value")
                compare(values.map(cell => cell.text), [device.firmware, ...device.extra_firmware])
                compare(values[1].Accessible.name, "Firmware 2 FW2")
                verify(values[0].x > 0)
                compare(new Set(values.map(cell => cell.x)).size, 1)
                verify(values[0].lineCount > 1)
                verify(values.every(cell => cell.contentWidth <= cell.width + 1 && cell.x + cell.width <= versions.width))
            }
        } finally {
            bridge.state = original
        }
    }
}
