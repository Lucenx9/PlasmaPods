import QtQuick
import QtTest
import org.kde.kirigami as K
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "History"
    when: windowShown
    visible: true
    width: 335
    height: 562
    property int escapes: 0
    Keys.onEscapePressed: escapes++

    Pods.Bridge {
        id: bridge
        function watch() {}
        function call() { fail("Exploring a chart must not send commands") }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    readonly property var samples: [
        {at: 1700000000, levels: [100, 91, 62]},
        {at: 1700000300, levels: [85, 82, null]},
        {at: 1700001200, levels: [72, 65, 0]}
    ]

    function publish(rows, changes = {}) {
        bridge.state = Object.assign({status: "ready", current: "demo-0", revision: 5,
            history_enabled: true, history: {samples: rows, consumption: [20, 15], minutes: [120, 90]},
            device: {model: {name: "AirPods Pro", number: "A3048", controls: []}, levels: []}}, changes)
    }
    function open(rows, changes) {
        publish(rows, changes)
        panel.preferences = true
        findChild(panel, "openHistory").clicked()
        waitForRendering(panel, 250)
        const chart = findChild(panel, "historyChart")
        verify(!!chart && chart.visible, "Expected one battery chart")
        return chart
    }
    function cleanup() {
        height = 562
        escapes = 0
        panel.preferences = false
        bridge.state = {}
    }

    function test_full_window_fits() {
        const rows = Array.from({length: 48}, (_, i) => ({at: 1700000000 + i * 300, levels: [98-i, 90-i, 52]}))
        open(rows)
        verify(panel.contentHeight <= panel.height, "48 readings take " + panel.contentHeight + " pixels")
        compare(findChild(panel, "historyLevel0").text, "51%")
    }

    function test_trace_repaints() {
        const chart = open(samples)
        const plot = findChild(chart, "historyPlot")
        const traces = plot.children.find(child => child instanceof Canvas)
        let paints = 0
        traces.paint.connect(() => ++paints)
        // The panel can finish rendering before the first Canvas paint.
        traces.requestPaint()
        tryVerify(() => paints > 0)
        verify(waitForPolish(panel.Window.window))
        function check(change, expected, reason) {
            paints = 0
            change()
            verify(waitForPolish(panel.Window.window))
            compare(paints > 0, expected, reason)
        }

        const rows = JSON.parse(JSON.stringify(samples))
        check(() => publish(rows, {volume: 60}), false, "Unrelated snapshot")
        check(() => publish(rows, {device: {headphones: true}}), true, "Single trace")
        const changed = [rows[0], {at: rows[1].at, levels: [85, 82, 0]}, rows[2]]
        check(() => publish(changed, {device: {headphones: true}}), false, "Hidden case level")
        check(() => publish(rows), true, "All three traces")
        check(() => publish(changed), true, "Missing case level becomes zero")
        const gap = [rows[0], {at: rows[1].at - 1, levels: changed[1].levels}, rows[2]]
        check(() => publish(gap), true, "Pause longer than 15 minutes")
        check(() => publish(gap.slice(0, 2)), true, "Fewer samples")
        check(() => plot.width += 10, true, "Width")
        check(() => plot.height += 10, true, "Height")
        chart.K.Theme.inherit = false
        chart.K.Theme.backgroundColor = "white"
        verify(waitForPolish(panel.Window.window))
        check(() => chart.K.Theme.backgroundColor = "black", true, "Dark theme")
    }

    function test_fits_until_estimates_arrive() {
        const chart = open(samples, {language: 2, history: {samples}})
        verify(panel.contentHeight <= panel.height, "The estimate hint hides the chart legend")
        verify(findChild(chart, "historyLevel2").visible)
        verify(!findChild(panel, "runtime0").visible, "Hide the empty table while estimates are pending")
    }

    function test_current_estimates_data() {
        return [
            {tag: "minutes", minutes: [0, 59], times: ["≈ 0 min", "≈ 59 min"]},
            {tag: "hours", minutes: [60, 202], times: ["≈ 1 h", "≈ 3 h 22 min"]},
            {tag: "partial", minutes: [1940, null], times: ["≈ 32 h 20 min", "—"]}
        ]
    }
    function test_current_estimates(data) {
        const chart = open(samples, {history: {samples, minutes: data.minutes, consumption: [3, 400]}})
        chart.value = 0
        const bottom = chart.mapToItem(panel, 0, chart.height).y
        const clear = findChild(panel, "clearHistory")
        for (let i = 0; i < 2; ++i) {
            const runtime = findChild(panel, "runtime" + i)
            compare(runtime.text.replace(/\s/g, " "), data.times[i])
            const usage = findChild(panel, "usage" + i)
            const side = i ? bridge.translate("Right") : bridge.translate("Left")
            for (const [label, title] of [[runtime, bridge.translate("Time left")], [usage, bridge.translate("Drain")]]) {
                verify(label.Accessible.name.includes(side))
                verify(label.Accessible.name.includes(title))
                verify(label.Accessible.name.includes(label.text))
            }
            verify(runtime.mapToItem(panel, 0, 0).y >= bottom)
            verify(runtime.mapToItem(clear, 0, runtime.height).y <= 0)
            verify(runtime.mapToItem(panel, runtime.width, 0).x <= panel.width)
        }
    }

    function test_large_estimates_fit() {
        const chart = open(samples, {language: 2})
        const usage = findChild(panel, "usage0")
        const labels = usage.parent.children.filter(child => child.font)
        const sizes = labels.map(label => label.font.pixelSize)
        try {
            for (const label of labels) label.font.pixelSize = 27
            verify(waitForPolish(panel.Window.window))
            verify(chart.mapToItem(panel, chart.width, 0).x <= panel.width, "Estimates must not widen the chart")
            verify(!usage.visible)
            for (let i = 0; i < 2; ++i) {
                const estimate = findChild(panel, "estimate" + i)
                verify(estimate.visible && estimate.text.includes(findChild(panel, "usage" + i).text))
                const duration = findChild(panel, "runtime" + i).text.replace(/\s/g, " ")
                verify(estimate.text.replace(/\s/g, " ").includes(duration))
                verify(estimate.mapToItem(panel, estimate.width, 0).x <= panel.width, "Keep the drain rate visible")
            }
        } finally {
            labels.forEach((label, index) => label.font.pixelSize = sizes[index])
        }
        tryCompare(usage, "visible", true)
    }

    function test_keyboard_and_accessible_actions() {
        const chart = open(samples)
        compare(chart.Accessible.role, Accessible.Slider)
        compare(chart.Accessible.name, bridge.translate("Battery history"))
        compare(chart.value, 2)
        compare(findChild(chart, "historyLevel2").text, "0%")
        findChild(panel, "history").forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Tab)
        verify(chart.activeFocus)
        keyClick(Qt.Key_Left)
        compare(chart.value, 1)
        compare(findChild(chart, "historyLevel2").text, "—")
        verify(chart.Accessible.description.includes(bridge.translate("Case") + " —"))
        chart.Accessible.decreaseAction()
        compare(findChild(chart, "historyLevel0").text, "100%")
        chart.Accessible.increaseAction()
        compare(findChild(chart, "historyLevel0").text, "85%")
        chart.value = 0
        compare(findChild(chart, "historyLevel0").text, "100%")
        keyClick(Qt.Key_End)
        compare(chart.value, 2)
        keyClick(Qt.Key_Home)
        compare(chart.value, 0)
        keyClick(Qt.Key_Escape)
        compare(chart.value, 2)
        compare(escapes, 0)
        keyClick(Qt.Key_Escape)
        compare(escapes, 1, "Plasma can close the popup")
        keyClick(Qt.Key_Tab)
        verify(findChild(panel, "clearHistory").activeFocus)
    }

    function test_pointer_inspects_real_time_and_pins() {
        const chart = open(samples)
        const plot = findChild(chart, "historyPlot")
        const x = plot.width / 4
        mouseMove(plot, x, 45)
        compare(chart.value, 1)
        mouseMove(panel, 2, 2)
        compare(chart.value, 2)
        mouseClick(plot, x, 45)
        mouseMove(panel, 2, 2)
        compare(chart.value, 1)
        mouseClick(plot, x, 45)
        compare(chart.value, 2)
        mousePress(plot, plot.width - 1, 45)
        mouseMove(plot, 1, 45)
        compare(chart.value, 0)
        mouseRelease(plot, 1, 45)
        mouseMove(panel, 2, 2)
        compare(chart.value, 0)
        publish(samples.slice(1))
        compare(findChild(chart, "historyLevel0").text, "72%")
    }

    function test_pointer_reuses_sample_positions() {
        let reads = 0
        const rows = Array.from({length: 48}, (_, i) => ({
            get at() { ++reads; return 1700000000 + i * 300 },
            levels: [98 - i, 90 - i, 52]
        }))
        const chart = open(rows)
        const plot = findChild(chart, "historyPlot")
        mouseMove(plot, plot.width - 2, 45)
        verify(chart.previewing)
        reads = 0
        mouseMove(plot, plot.width - 1, 45)
        compare(chart.value, 47)
        compare(reads, 0, "Motion within the same slot should reuse sample positions")
        mouseMove(panel, 0, 0)
    }

    function test_pointer_midpoints_follow_spacing_changes() {
        const chart = open(samples)
        const plot = findChild(chart, "historyPlot")
        plot.width = 240
        mouseMove(plot, 29, 45)
        compare(chart.value, 0)
        mouseMove(plot, 30, 45)
        compare(chart.value, 1, "An exact tie goes to the later sample")
        publish([samples[0], samples[1], {at: 1700100000, levels: [30, 25, 0]}])
        compare(chart.value, 0, "A pause switches to even spacing under the pointer")
        mouseMove(plot, 60, 45)
        compare(chart.value, 1)
        publish([samples[0], {at: 1700000900, levels: [80, 77, 0]}, samples[2]])
        compare(chart.value, 0, "The same number of samples can have different intervals")
        mouseMove(panel, 0, 0)
    }

    function test_pin_newest_reading_data() {
        return [{tag: "pin"}, {tag: "release", release: true}]
    }

    function test_pin_newest_reading(data) {
        const chart = open(samples.slice(0, 2))
        const plot = findChild(chart, "historyPlot")
        mouseClick(plot, plot.width - 1, 45)
        if (data.release) mouseClick(plot, plot.width - 1, 45)
        publish(samples)
        compare(findChild(chart, "historyLevel0").text, data.release ? "72%" : "85%")
    }

    function test_scrolling_cancels_touch_preview() {
        height = 400
        const chart = open(samples)
        const plot = findChild(chart, "historyPlot")
        const x = plot.width / 4
        const touch = touchEvent(panel)
        const start = plot.mapToItem(panel, x, 45)
        touch.press(0, panel, start.x, start.y).commit()
        tryCompare(chart, "value", 1)
        for (const dy of [20, 40, 60, 80]) {
            touch.move(0, panel, start.x, start.y - dy).commit()
            wait(20)
        }
        touch.release(0, panel, start.x, start.y - 80).commit()
        tryVerify(() => panel.contentY > 0 && !panel.moving)
        compare(chart.value, 2)
    }

    function test_touch_and_sliding_window() {
        const chart = open(samples)
        const plot = findChild(chart, "historyPlot")
        const x = plot.width / 4
        const touch = touchEvent(plot)
        touch.press(0, plot, x, 45).commit()
        touch.release(0, plot, x, 45).commit()
        tryCompare(chart, "value", 1)
        const next = samples.slice(1).concat([{at: 1700001500, levels: [65, 60, 0]}])
        publish(next)
        compare(findChild(chart, "historyLevel0").text, "85%")
        touch.press(0, plot, 1, 45).commit()
        touch.release(0, plot, 1, 45).commit()
        tryCompare(chart, "value", 2)
        compare(findChild(chart, "historyLevel0").text, "65%")
    }

    function test_pin_survives_a_repeated_time_in_a_rolling_window() {
        const rows = Array.from({length: 50}, (_, i) =>
            ({at: 1700000000 + i * 300, levels: [100 - i, 50, 50]}))
        rows[4].at = rows[2].at
        const chart = open(rows.slice(0, 48))
        chart.value = 2
        for (let i = 1; i <= 2; ++i) {
            publish(rows.slice(i, i + 48))
            compare(findChild(chart, "historyLevel0").text, "98%")
        }
    }

    function test_preview_tracks_the_nearest_sample_when_data_changes() {
        const chart = open(samples)
        const plot = findChild(chart, "historyPlot")
        mouseMove(plot, Math.round(plot.width * 0.6), 45)
        compare(chart.value, 1)
        publish([...samples, {at: 1700001800, levels: [64, 60, 0]}])
        compare(chart.value, 2)
        mouseMove(panel, 0, 0)
    }

    function test_static_chart_leaves_the_tab_order() {
        const chart = open(samples)
        chart.forceActiveFocus(Qt.TabFocusReason)
        verify(chart.activeFocus)
        publish(samples.slice(0, 1))
        compare(chart.Accessible.role, Accessible.StaticText)
        verify(!chart.activeFocus)
        findChild(panel, "history").forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Tab)
        verify(findChild(panel, "clearHistory").activeFocus)
        publish(samples)
        verify(chart.activeFocusOnTab)
    }

    function test_repeated_clock_time() {
        const rows = [...samples, {at: samples[1].at, levels: [65, 60, 0]},
                      {at: 1700001800, levels: [55, 50, 0]}]
        const chart = open(rows)
        chart.Accessible.decreaseAction()
        compare(findChild(chart, "historyLevel0").text, "65%")
        chart.value = 3
        chart.Accessible.decreaseAction()
        compare(findChild(chart, "historyLevel0").text, "72%")
    }

    function test_close_levels_keep_all_markers_visible_data() {
        return [
            {tag: "equal", levels: [100, 100, 100]},
            {tag: "buds", levels: [100, 99, 60]},
            {tag: "right-and-case", levels: [100, 99, 99]},
            {tag: "left-and-right", levels: [100, 100, 99]}
        ]
    }
    function test_close_levels_keep_all_markers_visible(data) {
        const chart = open([samples[0], {at: 1700100000, levels: data.levels}])
        const plot = findChild(chart, "historyPlot")
        // The pause isolates the last point so a trace cannot stand in for its marker.
        const image = grabImage(panel)
        for (let i = 0; i < chart.parts.length; ++i) {
            const point = plot.mapToItem(panel, plot.width, (1 - data.levels[i] / 100) * plot.height)
            const pixels = []
            for (let x = -10; x < 10; ++x)
                for (let y = -10; y < 10; ++y)
                    pixels.push(image.pixel(point.x + x, point.y + y))
            verify(pixels.some(pixel => Qt.colorEqual(pixel, chart.colors[i])), chart.parts[i] + " marker hidden")
        }
    }

    function test_missing_levels_and_pauses() {
        const rows = [...samples, {at: 1700100000, levels: [20, 40, 50]},
                      {at: 1700099000, levels: [15, 35, 40]}]
        open(rows)
        bridge.state = {status: "offline", revision: 6}
        verify(!findChild(panel, "historyChart")?.visible)
        // The same samples must paint again after reconnecting.
        const chart = open(rows, {revision: 7})
        const plot = findChild(chart, "historyPlot")
        // A missing component, a long pause and a clock correction all break the trace.
        let image
        const origin = plot.mapToItem(panel, 0, 0)
        function ink(start, end, top = 0) {
            let count = 0
            for (let x = Math.round(start * plot.width); x < Math.round(end * plot.width); ++x) {
                for (let y = Math.round(top * plot.height); y < plot.height; ++y) {
                    const pixel = image.pixel(origin.x + x, origin.y + y)
                    if (Math.max(pixel.r, pixel.g, pixel.b) - Math.min(pixel.r, pixel.g, pixel.b) > 0.2) count++
                }
            }
            return count
        }
        // The controls can render a frame before the Canvas paints its traces.
        tryVerify(() => {
            image = grabImage(panel)
            return ink(0.08, 0.2) > 0
        }, 500, "Connected readings")
        // The earbuds stay above 50%. Joining the case's 62% and 0% would cross below it.
        compare(ink(0.20, 0.30, 0.5), 0, "No line across a missing case reading")
        compare(ink(0.55, 0.70), 0, "No line across the pause")
        verify(ink(0.73, 0.77) > 0, "Isolated readings remain visible")
        compare(ink(0.80, 0.90), 0, "No line backwards in time")
        chart.Accessible.decreaseAction()
        compare(findChild(chart, "historyLevel0").text, "20%")
    }

    function test_restart_cancels_drag() {
        const chart = open(samples)
        const plot = findChild(chart, "historyPlot")
        mousePress(plot, 1, 45)
        compare(chart.value, 0)
        publish(samples, {revision: 1})
        mouseRelease(plot, 1, 45)
        compare(chart.value, 2)
        chart.Accessible.decreaseAction()
        publish(samples, {current: "demo-1"})
        verify(!findChild(panel, "historyChart")?.visible)
        findChild(panel, "openHistory").clicked()
        compare(findChild(panel, "historyChart").value, 2)
    }

    function test_headphones_and_clear() {
        const chart = open(samples, {device: {headphones: true}})
        verify(chart.Accessible.description.includes(bridge.translate("Headphones") + " 72%"))
        verify(!findChild(chart, "historyLevel1"))
        publish([])
        verify(!findChild(panel, "historyChart")?.visible)
        publish(samples.slice(0, 1))
        compare(findChild(panel, "historyLevel0").text, "100%")
        publish(samples, {history_enabled: false})
        verify(!findChild(panel, "historyChart")?.visible)
    }
}
