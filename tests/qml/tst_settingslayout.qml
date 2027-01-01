import QtQuick
import QtTest
import org.kde.kirigami as K
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "SettingsLayout"
    when: windowShown
    width: 335
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function initTestCase() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true, "This test requires the demo service")
    }

    function init() {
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

    function test_history_headings_sit_over_their_columns() {
        const original = bridge.state
        try {
            bridge.state = Object.assign({}, original, {
                history_enabled: true, history: {samples: [{at: 1700000000, levels: [81, 92, 63]}]}
            })
            findChild(panel, "openHistory").clicked()
            waitForRendering(panel, 250)
            // The usage table repeats Left and Right. Only the chart legend has Case.
            const headings = visibleText(panel, bridge.translate("Case")).parent.parent
            const parts = ["Left", "Right", "Case"].map(part => bridge.translate(part))
            for (const [index, level] of [81, 92, 63].entries()) {
                const heading = visibleText(headings, parts[index])
                const reading = visibleText(panel, level + "%")
                verify(heading && reading, parts[index])
                fuzzyCompare(heading.mapToItem(panel, heading.width / 2, 0).x,
                             reading.mapToItem(panel, reading.width / 2, 0).x, 1, parts[index])
                // The labels fill their cells, so equal bounds alone do not center the text.
                compare(heading.horizontalAlignment, Text.AlignHCenter)
                compare(reading.horizontalAlignment, Text.AlignHCenter)
            }
        } finally {
            bridge.state = original
        }
    }

    function test_logo_follows_the_text_color() {
        findChild(panel, "openUpdates").clicked()
        const logo = findChild(panel, "logo")
        verify(logo?.visible)
        compare(logo.color, logo.K.Theme.textColor)
    }

    function test_call_action_fits() {
        mouseClick(findChild(panel, "openHardware"))
        const picker = findChild(panel, "calls")
        tryCompare(picker, "visible", true)
        metrics.font = picker.font
        const needed = metrics.advanceWidth(picker.displayText)
        tryVerify(() => picker.availableWidth >= needed, 500, "Call action clipped " + needed)
    }

    function test_settings_fit_with_all_sections() {
        const disconnect = findChild(panel, "disconnectPair")
        verify(disconnect.visible)
        // At standard size the last action must fit on opening. Large text may require scrolling.
        if (panel.K.Theme.defaultFont.pointSize > 10)
            disconnect.forceActiveFocus(Qt.TabFocusReason)
        tryVerify(() => {
            const top = disconnect.mapToItem(panel, 0, 0).y
            return top >= 0 && top + disconnect.height <= panel.height
        }, 500, "Disconnect is outside the settings viewport")
    }

    function test_charging_keeps_percentages_aligned() {
        const labels = bridge.state.device.levels.map(n => visibleText(panel, n + "%"))
        verify(labels.every(label => !!label))
        const edges = labels.map(label => label.mapToItem(panel, label.width, 0))
        // Side-by-side readings share a baseline. Stacked readings share a right edge.
        const aligned = axis => edges.every(point => Math.abs(point[axis] - edges[0][axis]) <= 1)
        verify(aligned("y") || (panel.K.Theme.defaultFont.pointSize > 10 && aligned("x")),
               "Misaligned readings " + edges)
    }

    function test_charging_headphones_label_fits() {
        const original = bridge.state
        try {
            const device = {headphones: true, levels: [100], charging: [true], settings: {}}
            bridge.state = Object.assign({}, original, {device, language: 1})
            verify(waitForPolish(panel.Window.window))
            compare(visibleText(panel, "Headphones").lineCount, 1)
        } finally {
            bridge.state = original
        }
    }

    function test_sections_fit_large_type() {
        const row = findChild(panel, "openDiagnostics")
        const originalSize = row.font.pixelSize
        try {
            row.font.pixelSize = 22
            tryVerify(() => {
                const label = visibleText(row, row.text)
                return label && !label.truncated && label.paintedWidth <= label.width + 1
                    && label.paintedHeight <= row.height
            }, 500, "Large labels must fit without eliding section names")
        } finally {
            row.font.pixelSize = originalSize
        }
    }

    function test_updates_title_fits_beside_back() {
        const original = bridge.state
        try {
            bridge.state = Object.assign({}, original, {language: 2})
            const entry = findChild(panel, "openUpdates")
            entry.clicked()
            verify(waitForPolish(panel.Window.window))
            const title = visibleText(panel, entry.text)
            const back = findChild(panel, "preferences")
            verify(back.visible)
            verify(!title.truncated, title.text)
            verify(title.paintedHeight <= title.height)
            verify(title.mapToItem(back, title.paintedWidth, 0).x <= 0)
        } finally {
            bridge.state = original
        }
    }

    function test_desktop_mode_changes_require_listening_modes() {
        const original = bridge.state
        const hint = bridge.translate("Assign keyboard shortcuts in System Settings → Keyboard → Shortcuts → PlasmaPods.")
        findChild(panel, "openDesktop").clicked()
        const osd = findChild(panel, "osd")
        verify(osd.visible && !!visibleText(panel, hint))
        try {
            for (const model of [{number: "A1523", controls: ["microphone"]}, null]) {
                bridge.state = Object.assign({}, original, {device: {model}, modes: []})
                verify(!osd.visible)
                verify(!!visibleText(panel, hint), "Connect and Disconnect work with every model")
                verify(findChild(panel, "alerts").visible)
            }
        } finally {
            bridge.state = original
        }
        verify(osd.visible && !!visibleText(panel, hint))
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
            verify(row.visible, row.objectName)
            compare(row.Accessible.role, Accessible.Button, row.objectName)
            verify(row.height >= 40, row.objectName + " height " + row.height)
            row.Accessible.pressAction()
            verify(!row.visible && visibleText(panel, row.text), row.objectName)
            findChild(panel, "preferences").clicked()
            verify(row.visible, row.objectName)
        }
    }

    function test_diagnostics_identify_the_pair_and_select_the_report_command() {
        findChild(panel, "openDiagnostics").clicked()
        const original = bridge.state
        try {
            verify(visibleText(panel, original.name))
            const name = "Pods <work> & home"
            bridge.state = Object.assign({}, original, {name})
            verify(visibleText(panel, name))
            verify(visibleText(panel, original.device.model.name + " · " + original.device.model.number))
            const serials = findChild(panel, "serialToggle")
            serials.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Tab)
            const command = findChild(panel, "reportCommand")
            verify(command.activeFocus && command.readOnly)
            compare(command.selectedText, "plasmapods-cli diagnostics")
            keyClick(Qt.Key_Tab)
            verify(findChild(panel, "forgetPair").activeFocus)
        } finally {
            bridge.state = original
        }
    }

    function test_diagnostics_keep_the_codec_with_its_label() {
        const original = bridge.state
        const codec = "AAC".repeat(26)
        try {
            findChild(panel, "openDiagnostics").clicked()
            bridge.state = Object.assign({}, original, {codec, volume: 0})
            verify(waitForPolish(panel.Window.window))
            const reading = visibleText(panel, codec)
            const label = visibleText(panel, bridge.translate("Audio output"))
            verify(reading && label)
            verify(reading.lineCount > 1 && reading.paintedWidth <= reading.width + 1,
                   "A long codec must wrap without pushing the label out of the panel")
            verify(label.paintedWidth <= label.width + 1 && label.width > 0)
            compare(reading.Accessible.name, label.text + " " + codec)
            verify(label.Accessible.ignored)
        } finally {
            bridge.state = original
        }
    }

    function test_missing_output() {
        const original = bridge.state
        try {
            mouseClick(findChild(panel, "openAudio"))
            const output = findChild(panel, "output")
            tryCompare(output, "visible", true)
            bridge.state = Object.assign({}, original, {volume: null})
            verify(!output.enabled)
            compare(output.Accessible.name, bridge.translate("Output unavailable"))
            bridge.state = original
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
