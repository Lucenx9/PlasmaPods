import QtQuick
import QtTest
import org.kde.kirigami as K
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "PopupLayout"
    when: windowShown
    width: 335
    height: 562
    visible: true

    ToggleBridge { id: bridge }
    Rectangle { anchors.fill: parent; color: panel.K.Theme.backgroundColor }
    Pods.Panel {
        id: panel
        api: bridge
        width: parent.width
        height: implicitHeight
        K.Theme.inherit: false
        K.Theme.textColor: "#fcfcfc"
        K.Theme.backgroundColor: "#202326"
        K.Theme.linkColor: "#3daee9"
    }

    function init() {
        const model = {number: "A3048", name: "AirPods Pro 2", controls: ["mode", "level"]}
        const device = {model, levels: [80, 92, 64], charging: [false, false, true],
                        optimized: [true, false, false], settings: {mode: 3}}
        bridge.previous = ""
        bridge.state = {status: "ready", modes: [1, 2, 3, 4], device, volume: 62}
        verify(waitForPolish(panel.Window.window))
    }

    function test_optimized_ring_alignment() {
        const left = findChild(panel, "art0")
        for (let slot = 0; slot < 3; slot++) {
            const gauge = findChild(panel, "gauge" + slot)
            const status = findChild(gauge, "optimizedStatus")
            compare(status.visible ? status.text : "", slot === 0 ? bridge.translate("Optimized") : "")
            const art = findChild(gauge, "art" + slot)
            compare(art.height, left.height, art.objectName)
            compare(art.mapToItem(panel, 0, 0).y, left.mapToItem(panel, 0, 0).y)
        }
    }

    function test_charging_reading_centered() {
        const gauge = findChild(panel, "gauge2")
        const art = findChild(gauge, "art2")
        const reading = findChild(gauge, "reading")
        fuzzyCompare(reading.mapToItem(panel, reading.width / 2, 0).x, art.mapToItem(panel, art.width / 2, 0).x, 1)
    }

    function test_volume_slider_keeps_length() {
        const label = findChild(panel, "volumeLabel")
        const slider = label.parent.children.find(item => item.Accessible.name === bridge.translate("AirPods volume"))
        bridge.state = Object.assign({}, bridge.state, {volume: 5})
        verify(waitForPolish(panel.Window.window))
        compare(label.text, "5%")
        const length = slider.width
        bridge.state = Object.assign({}, bridge.state, {volume: 100})
        verify(waitForPolish(panel.Window.window))
        compare(label.text, "100%")
        compare(slider.width, length)
    }

    function test_press_feedback_before_release() {
        const mode = findChild(panel, "mode2")
        mouseMove(mode, 10, 10)
        const hover = String(mode.background.color)
        mousePress(mode, 10, 10)
        const pressed = String(mode.background.color)
        mouseMove(panel, 1, 1)
        mouseRelease(panel, 1, 1)
        verify(!mode.selected)
        verify(pressed !== hover, "Press and hover must look distinct")
    }

    function test_mode_label_padding() {
        const mode = findChild(panel, "mode3")
        verify(mode.selected)
        const label = mode.contentItem.children.find(item => item.text === mode.text)
        verify(mode.width >= label.paintedWidth + 8, label.text + " " + label.paintedWidth + " in " + mode.width)
    }

    function test_mode_wait_keeps_controls_in_place_data() {
        return [{tag: "transparency", mode: 3}, {tag: "adaptive", mode: 4}, {tag: "off", mode: 1},
                {tag: "older service", mode: 3, legacy: true}]
    }

    function test_mode_wait_keeps_controls_in_place(data) {
        const model = Object.assign({}, bridge.state.device.model, {controls: ["mode", "level", "allowOff", "conversation"]})
        const y = name => findChild(panel, name).mapToItem(panel, 0, 0).y
        function layout(mode, waiting = false) {
            const settings = {mode, level: 50, allowOff: 1, conversation: 1}
            const pendingEdits = waiting && !data.legacy ? {mode: {value: 2, state: "sent"}} : {}
            const device = Object.assign({}, bridge.state.device, {model, settings, pendingEdits})
            bridge.state = Object.assign({}, bridge.state, {device, pending: waiting && data.legacy ? 2 : null})
            verify(waitForPolish(panel.Window.window))
            compare(findChild(panel, "modeStatus").visible, waiting)
            return [panel.contentHeight, y("mode2"), y("conversation"), y("volume")]
        }
        const before = layout(data.mode)
        compare(layout(data.mode, true), before)
        // Only a new Reading can remove the Adaptive slider or the Off warning.
        const confirmed = layout(2)
        if (data.mode === 3) compare(confirmed, before)
        else verify(confirmed[0] < before[0])
    }

    function oneAirPodLayout(mode, conversation, refresh = true, session = {}) {
        const model = Object.assign({}, bridge.state.device.model, {controls: ["mode", "one", "allowOff", "conversation"]})
        const settings = {mode: 3, one: 0, allowOff: 1, conversation: 0}
        const pendingEdits = {one: {value: 1, state: "unconfirmed"}}
        if (conversation) pendingEdits.conversation = {value: 1, state: "sent"}
        if (mode) pendingEdits.mode = {value: 1, state: "sent"}
        const device = Object.assign({}, bridge.state.device, {model, worn: 1, settings, pendingEdits})
        const canRefreshOne = refresh && !mode && !conversation
        bridge.publish(test, Object.assign({}, bridge.state, {device, modes: [1, 3], canRefreshOne}, session))
        verify(waitForPolish(panel.Window.window))
        return findChild(panel, "volume").mapToItem(panel, 0, 0).y
    }

    function test_mode_wait_with_one_airpod_data() {
        return [{tag: "refresh available", refresh: true}, {tag: "refresh unavailable", refresh: false},
                {tag: "already waiting", refresh: false, other: true}]
    }

    function test_mode_wait_with_one_airpod(data) {
        const layout = (mode, other = data.other) => oneAirPodLayout(mode, other, data.refresh)
        const before = layout(false)
        const hint = findChild(panel, "listeningFeedback")
        compare(hint.height, hint.implicitHeight)
        compare(layout(true), before)
        const status = findChild(panel, "modeStatus")
        compare(status.visible, !data.other)
        if (!data.other) {
            // Either edit can start or settle first. Show the wait only once.
            compare(layout(true, true), before)
            verify(!status.visible)
            compare(hint.text, bridge.translate("Waiting for AirPods…"))
            compare(layout(true), before)
            verify(status.visible)
            compare(layout(false), before)
            compare(layout(false, true), before)
            compare(layout(true, true), before)
            compare(layout(false, true), before)
        } else {
            compare(hint.text, bridge.translate("Waiting for AirPods…"))
        }
        compare(layout(false), before)
        // A restart on the same pair must drop the previous hint's reserved height.
        layout(true)
        oneAirPodLayout(true, data.other, data.refresh, {sessionRevision: 10})
        tryVerify(() => hint.text === bridge.translate("Waiting for AirPods…") && hint.height === hint.implicitHeight)
    }

    function test_overlapping_edits_at_large_text_size_data() {
        return [{tag: "narrow", width: 335}, {tag: "regular", width: 402}]
    }

    function test_overlapping_edits_at_large_text_size(data) {
        const title = findChild(findChild(panel, "conversation"), "toggleTitle")
        const size = title.font.pixelSize
        const originalWidth = width
        try {
            width = data.width
            title.font.pixelSize = 21
            const before = oneAirPodLayout(false, false)
            compare(oneAirPodLayout(true, false), before)
            compare(oneAirPodLayout(true, true), before)
            compare(oneAirPodLayout(false, false), before)
        } finally {
            title.font.pixelSize = size
            width = originalWidth
        }
    }

    function test_new_session_with_pending_edits() {
        const before = oneAirPodLayout(false, false)
        const hint = findChild(panel, "listeningFeedback")
        for (const session of [{current: "b"}, {sessionRevision: 11}]) {
            const waiting = oneAirPodLayout(true, true, true, session)
            compare(hint.height, hint.implicitHeight)
            compare(oneAirPodLayout(true, false), waiting)
            compare(oneAirPodLayout(true, true), waiting)
            compare(oneAirPodLayout(false, false), before)
        }
        // Two pairs may show the same hint before the second starts waiting.
        oneAirPodLayout(false, false, true, {current: "c"})
        compare(oneAirPodLayout(true, true), before)
    }

    function test_mode_buttons_share_width_data() {
        return [{tag: "earbuds 402", width: 402, modes: [1, 2, 3, 4], controls: ["mode", "level"], count: 4},
                {tag: "earbuds 335", width: 335, modes: [1, 2, 3, 4], controls: ["mode", "level"], count: 4},
                {tag: "headphones 335", width: 335, modes: [1, 2, 3], controls: ["mode"], count: 3}]
    }

    // Fonts differ between desktops, so derive the expected widths from the captions.
    function test_mode_buttons_share_width(data) {
        const device = Object.assign({}, bridge.state.device,
                                     {model: {number: "A3048", name: "AirPods", controls: data.controls}})
        bridge.state = Object.assign({}, bridge.state, {modes: data.modes, device})
        width = data.width
        try {
            verify(waitForPolish(panel.Window.window))
            const buttons = [1, 3, 4, 2].map(mode => findChild(panel, "mode" + mode)).filter(mode => mode.visible)
            compare(buttons.length, data.count)
            const row = buttons[0].parent
            const label = button => button.contentItem.children.find(item => item.text === button.text)
            const narrowest = Math.min(...buttons.map(button => button.width))
            for (const button of buttons) {
                verify(button.width >= label(button).implicitWidth + 8, button.text + " " + button.width)
                fuzzyCompare(button.width, Math.max(narrowest, button.captionWidth), 1, button.text)
            }
            const last = buttons[buttons.length - 1]
            verify(last.mapToItem(row, last.width, 0).x <= row.width + 1, "The row stays inside the popup")
            // Give even the longest caption room so every button must have the same width.
            const widest = Math.max(...buttons.map(button => button.captionWidth))
            width += Math.max(0, (widest + 1) * buttons.length - row.width)
            verify(waitForPolish(panel.Window.window))
            for (const button of buttons)
                fuzzyCompare(button.width, row.width / buttons.length, 1, button.text)
        } finally {
            width = 335
        }
    }

    function test_mode_padding_survives_language_and_selection_changes() {
        for (const [language, adaptive] of [[1, true], [2, true], [2, false], [1, true]]) {
            const controls = adaptive ? ["mode", "level"] : ["mode"]
            const model = Object.assign({}, bridge.state.device.model, {controls})
            const modes = adaptive ? [1, 2, 3, 4] : [1, 2, 3]
            let initialWidth
            for (const mode of [3, ...modes, 3]) {
                const device = Object.assign({}, bridge.state.device, {model, settings: {mode}})
                bridge.state = Object.assign({}, bridge.state, {language, modes, device})
                verify(waitForPolish(panel.Window.window))
                const button = findChild(panel, "mode3")
                const label = button.contentItem.children.find(item => item.text === button.text)
                compare(button.selected, mode === 3)
                verify(button.width >= label.implicitWidth + 8, label.text + " in " + button.width)
                if (initialWidth !== undefined) compare(button.width, initialWidth)
                initialWidth = button.width
            }
        }
    }

    function test_microphone_status_and_action() {
        const stop = findChild(panel, "stopMic")
        const status = findChild(panel, "panelMicStatus")
        for (const [phase, flags, text] of [
            ["starting", {}, "Starting the microphone…"],
            ["active", {}, "Microphone in use"],
            ["active", {hdMicDictating: true}, "Dictation microphone in use"],
            ["active", {hdMicMuted: true}, "Microphone muted"],
            ["active", {hdMicStandby: true}, "Microphone still on between recordings"]
        ]) {
            bridge.state = Object.assign({status: "ready", device: bridge.state.device, hdMic: phase}, flags)
            verify(waitForPolish(panel.Window.window))
            verify(status.visible && stop.visible, text)
            compare(status.text, bridge.translate(text))
            verify(!status.truncated && status.paintedHeight <= status.height)
            const corner = status.mapToItem(stop, status.paintedWidth, status.paintedHeight)
            verify(corner.x <= 0 || corner.y <= 0, status.text)
            compare(stop.text, bridge.translate("Turn off HD"))
            verify(stop.Accessible.description.includes(status.text))
        }
        for (const phase of ["ready", "opening", "unmanaged", "off"]) {
            bridge.state = Object.assign({}, bridge.state, {hdMic: phase, hdMicStandby: false})
            verify(!status.visible && !stop.visible && !stop.enabled, phase)
            panel.preferences = true
            compare(findChild(panel, "settingsStopMic").visible, phase !== "off")
            panel.preferences = false
        }
    }

    function test_standby_keeps_volume_in_view() {
        const model = Object.assign({}, bridge.state.device.model, {controls: ["mode", "level", "conversation"]})
        const device = Object.assign({}, bridge.state.device, {model, settings: {mode: 4, level: 50, conversation: 1}})
        bridge.state = Object.assign({}, bridge.state, {device, hdMic: "active", hdMicStandby: true})
        verify(waitForPolish(panel.Window.window))
        verify(panel.contentHeight <= panel.height, panel.contentHeight + " in " + panel.height)
    }

    function test_default_output_fits_with_wear_status_and_microphone() {
        const device = Object.assign({}, bridge.state.device, {positions:["inEar", "inCase"]})
        bridge.state = Object.assign({}, bridge.state, {
            device, current:"a", pairs:[{id:"a", name:"Buds"}, {id:"b", name:"Max"}],
            language:2, hdMic:"active", default_output:true, codec:"AAC"
        })
        verify(waitForPolish(panel.Window.window))
        const status = findChild(panel, "connectionStatus")
        compare(status.text, "Uno indossato, uno nella custodia · AAC")
        verify(!status.truncated)
        verify(status.contentWidth <= status.width + 1)
        const volume = findChild(panel, "volume")
        const position = volume.mapToItem(panel, 0, 0)
        const length = volume.width
        const label = findChild(panel, "outputStatus")
        verify(label.visible && !label.truncated && label.contentWidth <= label.width + 1)
        bridge.state = Object.assign({}, bridge.state, {default_output:false})
        verify(waitForPolish(panel.Window.window))
        const action = findChild(panel, "setDefaultOutput")
        verify(action.visible && action.mapToItem(panel, action.width, 0).x <= panel.width)
        compare(volume.mapToItem(panel, 0, 0), position, "Changing the default must not move volume")
        compare(volume.width, length)
    }

    function test_pair_title_aligns_with_sections() {
        bridge.state = Object.assign({}, bridge.state, {name: "AirPods Pro 2", current: "a",
                                                        pairs: [{id: "a", name: "AirPods Pro 2"}, {id: "b", name: "Max"}]})
        verify(waitForPolish(panel.Window.window))
        const picker = findChild(panel, "pairPicker")
        verify(picker.visible)
        const titleX = picker.title.mapToItem(panel, 0, 0).x
        const mode = findChild(panel, "mode1")
        fuzzyCompare(titleX, mode.mapToItem(panel, 0, 0).x, 1)
        const status = findChild(panel, "connectionStatus")
        fuzzyCompare(titleX, status.mapToItem(panel, 0, 0).x, 1)
    }

    function test_dark_icons_data() {
        return [{tag: "ready", edits: {}}, {tag: "waiting", edits: {mode: {value: 2, state: "sent"}}}]
    }

    function test_dark_icons(data) {
        const device = Object.assign({}, bridge.state.device, {pendingEdits: data.edits})
        bridge.state = Object.assign({}, bridge.state, {device})
        const mode = findChild(panel, "mode1")
        compare(mode.enabled, !data.edits.mode)
        const icon = mode.contentItem.children.find(item => item.source !== undefined)
        waitForRendering(panel, 250)
        const image = grabImage(panel)
        const origin = icon.mapToItem(panel, 0, 0)
        let bright = 0
        for (let x = origin.x; x < origin.x + icon.width; x++)
            for (let y = origin.y; y < origin.y + icon.height; y++)
                if (image.red(x, y) > 130) bright++
        verify(bright > 10, "Light icon pixels " + bright)
    }
}
