import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "SettingsLayout"
    when: windowShown
    width: 335
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function init() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        panel.preferences = true
        waitForRendering(panel, 250)
    }

    function cleanup() {
        panel.preferences = false
    }

    function visibleText(parent, text) {
        if (!parent.visible) return null
        if (parent.text === text && parent.paintedWidth !== undefined) return parent
        for (const child of parent.children) {
            const found = visibleText(child, text)
            if (found) return found
        }
        return null
    }

    FontMetrics { id: metrics }

    function test_settings_identify_the_selected_pair() {
        const original = bridge.state
        const name = "AirPods Pro ".repeat(8).trim()
        const pairs = [{id: "demo-0", name}, {id: "demo-1", name}, {id: "demo-2", name: "Studio"}]
        try {
            bridge.state = Object.assign({}, original, {pairs, current: "demo-0", name})
            verify(visibleText(panel, name + " (1)"))
            waitForRendering(panel, 100)
            const first = grabImage(panel)
            bridge.state = Object.assign({}, original, {pairs, current: "demo-1", name})
            const title = visibleText(panel, name + " (2)")
            verify(title)
            waitForRendering(panel, 100)
            const second = grabImage(panel)
            const start = title.mapToItem(panel, 0, 0)
            let changed = 0
            for (let x = start.x; x < start.x + title.width; x++)
                for (let y = start.y; y < start.y + title.height; y++)
                    if (!Qt.colorEqual(first.pixel(x, y), second.pixel(x, y))) changed++
            verify(changed > 0, "The pair number must stay visible on long names")
            // A reported name can match another pair's numbered label.
            bridge.state = Object.assign({}, original, {pairs, current: "demo-2", name: name + " (2)"})
            verify(visibleText(panel, "Studio"))
        } finally {
            bridge.state = original
        }
    }

    function test_call_action_fits() {
        mouseClick(findChild(panel, "openHardware"))
        const picker = findChild(panel, "calls")
        tryCompare(picker, "visible", true)
        metrics.font = picker.font
        const needed = metrics.advanceWidth(picker.displayText)
        tryVerify(() => picker.availableWidth >= needed, 500, "Call action clipped " + needed)
    }

    function test_charging_keeps_percentages_aligned() {
        const labels = bridge.state.device.levels.map(n => visibleText(panel, n + "%"))
        verify(labels.every(label => !!label))
        const edges = labels.map(label => label.mapToItem(panel, label.width, 0).x)
        verify(Math.max(...edges) - Math.min(...edges) <= 1, "Right edges " + edges)
    }

    function test_sections_fit_large_type() {
        const row = findChild(panel, "openDiagnostics")
        row.font.pixelSize = 22
        tryVerify(() => {
            const label = visibleText(row, row.text)
            return label && !label.truncated && label.paintedWidth <= label.width + 1
                && label.paintedHeight <= row.height
        }, 500, "Large labels must fit without eliding section names")
    }

    function test_demo_version() {
        findChild(panel, "openUpdates").clicked()
        tryCompare(findChild(panel, "updateStatus"), "text",
                   bridge.translate("Updates are disabled in demo mode."))
        verify(!findChild(panel, "checkUpdates").visible)
        verify(findChild(panel, "installedVersion").text.includes("."))
    }

    function test_section_targets() {
        for (const page of ["Audio", "Profiles", "Hardware", "Desktop", "Nearby", "History", "Diagnostics", "Updates"]) {
            const row = findChild(panel, "open" + page)
            if (!row.visible) continue
            compare(row.Accessible.role, Accessible.Button, row.objectName)
            verify(row.height >= 40, row.objectName + " height " + row.height)
            row.Accessible.pressAction()
            verify(!row.visible && visibleText(panel, row.text), row.objectName)
            findChild(panel, "preferences").clicked()
            verify(row.visible, row.objectName)
        }
    }

    function test_pending_and_missing_output() {
        const original = bridge.state
        const title = bridge.translate("Waiting for AirPods…")
        try {
            mouseClick(findChild(panel, "openAudio"))
            const output = findChild(panel, "output")
            tryCompare(output, "visible", true)
            const device = Object.assign({}, original.device, {pendingEdits: {mode: {value: 3, state: "sent"}}})
            bridge.state = Object.assign({}, original, {device, volume: null})
            verify(!output.enabled)
            compare(output.Accessible.name, bridge.translate("Output unavailable"))
            verify(!!visibleText(panel, title))
            bridge.state = original
            verify(!visibleText(panel, title))
            verify(output.enabled)
        } finally {
            bridge.state = original
        }
    }

    function test_press_is_visible_and_can_be_canceled() {
        const row = findChild(panel, "openAudio")
        mouseMove(row, 20, row.height / 2)
        const hover = String(row.background.color)
        mousePress(row, 20, row.height / 2)
        const pressed = String(row.background.color)
        mouseMove(panel, 1, 1)
        mouseRelease(panel, 1, 1)
        verify(row.visible)
        verify(hover !== pressed, "Press should change the row highlight immediately")
        row.forceActiveFocus(Qt.TabFocusReason)
        verify(row.visualFocus && row.background.border.width > 0)
    }
}
