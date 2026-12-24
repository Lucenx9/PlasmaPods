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

    Rectangle { anchors.fill: parent; color: "white" }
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
    function ink() {
        const status = findChild(panel, "connectionStatus")
        const bottom = Math.floor(status.mapToItem(panel, 0, 0).y)
        const right = Math.floor(findChild(panel, "preferences").mapToItem(panel, 0, 0).x) - 40
        const image = grabImage(panel)
        const box = {left: right, right: 0, top: bottom, bottom: 0}
        for (let x = 0; x < right; x++)
            for (let y = 0; y < bottom; y++)
                if (image.red(x, y) + image.green(x, y) + image.blue(x, y) < 380) {
                    box.left = Math.min(box.left, x); box.right = Math.max(box.right, x)
                    box.top = Math.min(box.top, y); box.bottom = Math.max(box.bottom, y)
                }
        return box
    }

    function test_title_looks_the_same_with_one_or_more_pairs() {
        show("AirPods Pro 2", [])
        verify(!findChild(panel, "pairPicker").visible)
        const single = ink()
        verify(single.right > single.left)
        show("AirPods Pro 2", ["Max"])
        verify(findChild(panel, "pairPicker").visible)
        const several = ink()
        fuzzyCompare(several.left, single.left, 1)
        fuzzyCompare(several.right, single.right, 2)
        fuzzyCompare(several.bottom - several.top, single.bottom - single.top, 1)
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

    function test_keyboard_focus_is_visible() {
        show("AirPods Pro 2", ["Max"])
        const picker = findChild(panel, "pairPicker")
        findChild(panel, "preferences").forceActiveFocus(Qt.TabFocusReason)
        waitForRendering(panel, 250)
        const before = grabImage(panel)
        picker.forceActiveFocus(Qt.TabFocusReason)
        verify(picker.visualFocus)
        waitForRendering(panel, 250)
        const changed = changedPixels(before, grabImage(panel), picker)
        verify(changed > picker.width, "The focus frame must stay visible, changed pixels " + changed)
    }
}
