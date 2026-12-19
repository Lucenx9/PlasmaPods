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

    function action(parent) {
        if (parent instanceof QQC.Button && parent.visible && parent.text.startsWith(bridge.translate("Disable proximity")))
            return parent
        for (const child of parent.children) {
            const found = action(child)
            if (found) return found
        }
        return null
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
        const button = action(panel)
        const expected = bridge.translate("Disable proximity") + " · " + data.name
        if (data.tag === "long") {
            button.font.pixelSize = 20
            waitForRendering(panel, 100)
            verify(button.text.endsWith(" (3)"))
            verify(button.implicitWidth <= button.width)
        } else {
            compare(button.text.replace("\n", " · "), expected)
        }
        compare(button.Accessible.name, expected)
        button.clicked()
        compare(calls, [["forget", data.ids[0]]])
    }

    function cleanup() { calls = [] }

    function firstForgetAction() {
        const button = findChild(findChild(panel, "offlinePicker").parent, "forgetPair")
        return {button, dialog: findChild(button.parent, "confirmForget")}
    }

    function test_forget_long_pair_name() {
        failOnWarning(/Binding loop detected|Detected recursive rearrange/)
        const name = "AirPods Pro ".repeat(8).trim()
        bridge.state = {status:"multiple", pairs:[{id:"one", name}, {id:"two", name}]}
        const {button, dialog} = firstForgetAction()
        button.font.pixelSize = 32
        dialog.font.pixelSize = 32
        waitForRendering(panel, 100)
        compare(button.Accessible.name, bridge.translate("Forget pair…") + " · " + name + " (1)")
        verify(button.text.endsWith(" (1)"))
        const lines = button.text.split("\n")
        verify(lines.length >= (bridge.italian ? 3 : 2))
        verify(button.height >= lines.length * button.font.pixelSize)
        mouseClick(button)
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
        const {button, dialog} = firstForgetAction()
        verify(button.visible)
        compare(button.Accessible.name, "Forget pair… · Buds (1)")
        button.clicked()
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
                if (item.font.bold && item.text.startsWith("Buds")) titles.push(item)
                if (item.text.startsWith(bridge.translate("Last BLE reading"))) timestamps.push(item)
            }
            for (const child of item.children) collect(child)
        }
        collect(panel)
        compare(titles.map(label => label.text), ["Buds (1)", "Buds (2)"])
        compare(timestamps.length, 2)
        for (const label of timestamps) label.font.pixelSize = 32
        waitForRendering(panel, 100)
        for (const item of [...titles, ...timestamps, action(panel)])
            verify(item.mapToItem(panel, item.width, 0).x <= panel.width)
    }

    function test_name() {
        const name = "L&X " + "Pods".repeat(48)
        bridge.state = {status:"offline", pairs:[{id:"one", name}], nearby_ids:["one"]}
        waitForRendering(panel, 100)
        const button = action(panel)
        verify(!!button)
        verify(button.mapToItem(panel, button.width, 0).x <= panel.width, button.width.toString())
        keyClick(Qt.Key_X, Qt.AltModifier)
        wait(150)
        compare(calls, [])
        compare(button.Accessible.name, bridge.translate("Disable proximity") + " · " + name)
        button.forceActiveFocus(Qt.TabFocusReason)
        tryCompare(button.QQC.ToolTip, "visible", true)
        compare(button.QQC.ToolTip.text, button.Accessible.name)
    }
}
