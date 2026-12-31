import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

// Also runs with the desktop style, which draws its own picker text.
TestCase {
    name: "PairTitle"
    when: windowShown
    width: 335
    height: 562
    visible: true

    SystemPalette { id: colors }
    Rectangle { anchors.fill: parent; color: colors.window }
    Pods.Bridge {
        id: bridge
        function watch() {}
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function show(name, others) {
        const pairs = [{id: "a", name}].concat(others.map((other, i) => ({id: "b" + i, name: other})))
        bridge.state = {status: "ready", current: "a", name, pairs, volume: 60, muted: false,
                        device: {model: {name: "Buds", number: "A3048", controls: ["mode"]}}}
        verify(waitForPolish(panel.Window.window))
        waitForRendering(panel, 250)
    }

    // Bounds of the drawn title, above the status line and clear of the menu arrow.
    function ink(others) {
        // A blank name would move the arrow into the area being measured.
        const picker = findChild(panel, "pairPicker")
        let blank
        try {
            picker.title.opacity = 0
            show(" ", others)
            blank = grabImage(panel)
        } finally {
            picker.title.opacity = 1
        }
        show("AirPods Pro 2", others)
        compare(picker.visible, others.length > 0)
        const status = findChild(panel, "connectionStatus")
        const bottom = Math.floor(status.mapToItem(panel, 0, 0).y)
        let right = Math.floor(findChild(panel, "preferences").mapToItem(panel, 0, 0).x)
        if (picker.visible) {
            const arrow = picker.title.children.find(item => item.source !== undefined)
            const gap = arrow.x - picker.title.contentWidth
            verify(gap >= 0 && gap <= picker.title.font.pixelSize, "Gap after pair name: " + gap)
            right = Math.floor(arrow.mapToItem(panel, 0, 0).x)
        }
        const image = grabImage(panel)
        const box = {left: right, right: 0, top: bottom, bottom: 0}
        for (let x = 0; x < right; x++)
            for (let y = 0; y < bottom; y++)
                if (!Qt.colorEqual(image.pixel(x, y), blank.pixel(x, y))) {
                    box.left = Math.min(box.left, x); box.right = Math.max(box.right, x)
                    box.top = Math.min(box.top, y); box.bottom = Math.max(box.bottom, y)
                }
        return box
    }

    function test_title_looks_the_same_with_one_or_more_pairs() {
        const single = ink([])
        verify(single.right > single.left)
        const several = ink(["Max"])
        fuzzyCompare(several.left, single.left, 1)
        fuzzyCompare(several.right, single.right, 2)
        fuzzyCompare(several.top, single.top, 1)
        fuzzyCompare(several.bottom, single.bottom, 1)
    }

    function changedPixels(first, second, item) {
        const at = item.mapToItem(panel, 0, 0)
        let changed = 0
        for (let x = Math.ceil(at.x); x < at.x + item.width; x++)
            for (let y = Math.ceil(at.y); y < at.y + item.height; y++)
                if (!Qt.colorEqual(first.pixel(x, y), second.pixel(x, y))) changed++
        return changed
    }

    function test_long_name_keeps_the_pair_number() {
        const name = "AirPods Pro ".repeat(8).trim()
        show(name, [name])
        const first = grabImage(panel)
        const picker = findChild(panel, "pairPicker")
        compare(picker.displayText, name + " (1)")
        bridge.state = Object.assign({}, bridge.state, {current: "b0"})
        compare(picker.displayText, name + " (2)")
        waitForRendering(panel, 250)
        verify(changedPixels(first, grabImage(panel), picker) > 0, "The pair number must stay visible on long names")
    }

    function test_keyboard_focus_is_visible_data() {
        return [{tag: "native", nativeFrame: true}, {tag: "flat style without focus", nativeFrame: false}]
    }

    function test_keyboard_focus_is_visible(data) {
        show("AirPods Pro 2", ["Max"])
        const picker = findChild(panel, "pairPicker")
        if (data.nativeFrame) {
            checkFocus(picker)
            return
        }
        // Some styles leave a flat combo box unchanged on focus.
        const background = picker.background.opacity
        const content = picker.contentItem.opacity
        try {
            picker.background.opacity = 0
            picker.contentItem.opacity = 0
            const before = checkFocus(picker)
            compare(changedPixels(before, grabImage(panel), picker), 0)
        } finally {
            picker.background.opacity = background
            picker.contentItem.opacity = content
        }
    }

    function checkFocus(picker) {
        // A focused button can open its tooltip over the next title image.
        panel.forceActiveFocus()
        waitForRendering(panel, 250)
        const before = grabImage(panel)
        picker.forceActiveFocus(Qt.TabFocusReason)
        verify(picker.visualFocus)
        waitForRendering(panel, 250)
        const changed = changedPixels(before, grabImage(panel), picker)
        verify(changed > picker.width, "The focus frame must stay visible, changed pixels " + changed)
        panel.forceActiveFocus()
        waitForRendering(panel, 250)
        verify(!picker.visualFocus)
        return before
    }
}
