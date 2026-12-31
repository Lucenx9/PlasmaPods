import QtQuick
import QtTest
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "OfflineNames"
    visible: true
    when: windowShown
    width: 335
    height: 562
    property var calls: []

    Pods.Bridge {
        id: bridge
        function watch() {}
        function send(key, value) { test.calls.push([key, value]) }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    Pods.Toggle {
        id: toggle
        api: bridge
        symbol: "network-bluetooth"
        text: "Bluetooth"
        enabled: false
        enabledValue: true
        K.Theme.inherit: false
        K.Theme.textColor: "#fcfcfc"
        K.Theme.backgroundColor: "#202326"
        palette.active.text: "#232629"
    }
    function test_disabled_contrast() {
        const label = findChild(toggle.contentItem, "toggleTitle")
        compare(label.text, toggle.text)
        verify(label.color.r > 0.8, label.color.toString())
    }

    function row(index) { return findChild(panel, "offlinePair" + index) }
    function openMenu(index) {
        const button = findChild(row(index), "pairOptions")
        button.Accessible.pressAction()
        const menu = findChild(button, "pairMenu")
        tryCompare(menu, "opened", true)
        return menu
    }
    function test_disable_proximity_pair_data() {
        return [{tag:"first", ids:["one","two"], name:"Buds (1)", language:1},
                {tag:"filtered", ids:["two"], name:"Buds (3)", language:2},
                {tag:"unique", ids:["three"], name:"Solo", language:1},
                {tag:"long", ids:["two"], name:"Buds".repeat(22) + " (3)", language:2}]
    }

    function test_disable_proximity_pair(data) {
        const name = data.tag === "long" ? "Buds".repeat(22) : "Buds"
        const pairs = [{id:"one",name}, {id:"three",name:"Solo"}, {id:"two",name}]
        bridge.state = {status:"multiple", language:data.language, pairs, nearby_ids:data.ids}
        waitForRendering(panel, 100)
        const index = pairs.findIndex(pair => pair.id === data.ids[0])
        const label = findChild(row(index), "pairName")
        compare(label.text, data.name)
        if (data.tag === "long") {
            label.font.pixelSize = 20
            waitForRendering(panel, 100)
            verify(label.truncated)
            compare(label.elide, Text.ElideMiddle)
        }
        const menu = openMenu(index)
        const button = menu.itemAt(0)
        verify(button.visible && button.enabled)
        compare(button.text, bridge.translate("Disable proximity"))
        compare(button.Accessible.name, button.text + " · " + data.name)
        button.Accessible.pressAction()
        tryCompare(menu, "visible", false)
        compare(calls, [["forget", data.ids[0]]])
    }

    function cleanup() { calls = [] }

    function test_actions_align_with_and_without_a_menu() {
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Max"}]
        bridge.state = {status:"offline", current:"one", pairs}
        verify(waitForPolish(panel.Window.window))
        verify(findChild(row(0), "pairOptions").visible)
        verify(!findChild(row(1), "pairOptions").visible)
        const first = findChild(row(0), "pairAction")
        const second = findChild(row(1), "pairAction")
        compare(first.mapToItem(panel, first.width, 0).x, second.mapToItem(panel, second.width, 0).x)
    }

    function test_forget_long_pair_name() {
        failOnWarning(/Binding loop detected|Detected recursive rearrange/)
        const name = "AirPods Pro ".repeat(8).trim()
        bridge.state = {status:"multiple", pairs:[{id:"one", name}, {id:"two", name}]}
        const button = openMenu(0).itemAt(1)
        const nameLabel = findChild(row(0), "pairName")
        nameLabel.font.pixelSize = 32
        waitForRendering(panel, 100)
        compare(button.Accessible.name, bridge.translate("Forget pair…") + " · " + name + " (1)")
        verify(nameLabel.truncated)
        compare(nameLabel.elide, Text.ElideMiddle)
        verify(nameLabel.text.endsWith(" (1)"))
        mouseClick(button)
        const dialog = findChild(row(0), "confirmForget")
        tryCompare(dialog, "opened", true)
        keyClick(Qt.Key_Escape)
        tryCompare(dialog, "visible", false)
        compare(calls, [])
        dialog.font.pixelSize = 32
        openMenu(0).itemAt(1).Accessible.pressAction()
        tryCompare(dialog, "opened", true)
        try {
            waitForRendering(panel, 100)
            const label = findChild(dialog, "forgetName")
            compare(label.text, name + " (1)")
            verify(label.width <= dialog.availableWidth)
            compare(label.lineCount, 1)
            compare(label.elide, Text.ElideMiddle)
            for (const id of ["cancelForget", "eraseData"]) {
                const action = findChild(dialog, id)
                verify(action.mapToItem(panel, action.width, action.height).y <= panel.height)
            }
            const warning = findChild(dialog, "forgetWarning")
            verify(warning.height > 0 && warning.height < warning.contentHeight)
            keyClick(Qt.Key_Down)
            tryVerify(() => warning.contentY > 0)
        } finally {
            dialog.reject()
            tryCompare(dialog, "visible", false)
        }
    }

    function test_forget_distinguishes_offline_pairs_and_cancels_on_reorder() {
        const first = {id:"one", name:"Buds"}
        const second = {id:"two", name:"Buds"}
        bridge.state = {status:"multiple", language:1, pairs:[first, second]}
        waitForRendering(panel, 100)
        const button = openMenu(0).itemAt(1)
        verify(button.visible)
        compare(button.Accessible.name, "Forget pair… · Buds (1)")
        button.Accessible.pressAction()
        const dialog = findChild(row(0), "confirmForget")
        tryCompare(dialog, "opened", true)
        bridge.state = {status:"multiple", language:1, pairs:[second, first]}
        tryCompare(dialog, "visible", false)
        compare(calls, [])
    }
    function test_nearby_readings_distinguish_pairs() {
        const reading = {seenAt: Date.now(), levels: [50, 60, 70], charging: [false, false, false]}
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Buds"}]
        bridge.state = {status:"multiple", pairs, nearby:{one:reading, two:reading}, nearby_ids:["one", "two"]}
        waitForRendering(panel, 100)
        const titles = []
        const timestamps = []
        const collect = item => {
            if (item instanceof QQC.Label && item.visible) {
                if (item.text.startsWith("Buds")) titles.push(item)
                if (item.text.startsWith(bridge.translate("Last BLE reading"))) timestamps.push(item)
            }
            for (const child of item.children) collect(child)
        }
        collect(panel)
        compare(titles.map(label => label.text), ["Buds (1)", "Buds (2)"])
        compare(timestamps.length, 2)
        for (const label of timestamps) label.font.pointSize = 24
        waitForRendering(panel, 100)
        for (const item of [...titles, ...timestamps, findChild(row(1), "pairOptions")])
            verify(item.mapToItem(panel, item.width, 0).x <= panel.width)
    }

    function test_opt_out_hides_cached_readings_data() {
        return [{tag: "pair list", status: "multiple"}, {tag: "syncing", status: "sync"}]
    }
    function test_opt_out_hides_cached_readings(data) {
        const sample = level => ({seenAt: Date.now(), levels: [level, null, null], charging: []})
        const state = {status: data.status, pairs: [{id: "one", name: "One"}, {id: "two", name: "Two"}],
                       nearby: {one: sample(50), two: sample(80)}, nearby_ids: ["one", "two"]}
        bridge.state = state
        tryVerify(() => findChild(panel, "bleLevel0")?.text === "50%")
        bridge.state = Object.assign({}, state, {nearby_ids: ["two"]})
        tryVerify(() => findChild(panel, "bleLevel0")?.text === "80%")
        bridge.state = Object.assign({}, state, {nearby_ids: []})
        tryVerify(() => !findChild(panel, "bleLevel0")?.visible)
    }

    function test_reading_during_sync() {
        const reading = {seenAt:Date.now(), levels:[50,60,70], charging:[]}
        bridge.state = {status:"sync", pairs:[{id:"one",name:"Buds"}], nearby:{one:reading}}
        tryVerify(() => !!findChild(panel, "bleLevel0")?.visible, 500)
        compare(findChild(panel, "bleLevel0").text, "50%")
    }

    function test_name() {
        const name = "L&X " + "Pods".repeat(48)
        bridge.state = {status:"offline", pairs:[{id:"one", name}], nearby_ids:["one"]}
        waitForRendering(panel, 100)
        const button = findChild(row(0), "connectPair")
        verify(!!button)
        verify(button.mapToItem(panel, button.width, 0).x <= panel.width, button.width.toString())
        keyClick(Qt.Key_X, Qt.AltModifier)
        wait(150)
        compare(calls, [])
        compare(button.Accessible.name, bridge.translate("Connect") + " · " + name)
        button.forceActiveFocus(Qt.TabFocusReason)
        tryCompare(button.QQC.ToolTip, "visible", true)
        compare(button.QQC.ToolTip.text, button.Accessible.name)
    }
}
