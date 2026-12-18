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

    function test_forget_distinguishes_offline_pairs_and_cancels_on_reorder() {
        const first = {id:"one", name:"Buds"}
        const second = {id:"two", name:"Buds"}
        bridge.state = {status:"multiple", language:1, pairs:[first, second]}
        waitForRendering(panel, 100)
        const button = findChild(findChild(panel, "offlinePicker").parent, "forgetPair")
        verify(button.visible)
        compare(button.Accessible.name, "Forget pair… · Buds (1)")
        const dialog = findChild(button.parent, "confirmForget")
        button.clicked()
        tryCompare(dialog, "opened", true)
        bridge.state = {status:"multiple", language:1, pairs:[second, first]}
        tryCompare(dialog, "visible", false)
        compare(calls, [])
    }
    function test_nearby_readings_distinguish_pairs() {
        const reading = {seenAt: Date.now(), levels: [50, 60, 70], charging: [false, false, false]}
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Buds"}]
        bridge.state = {status:"multiple", language:1, pairs, nearby:{one:reading, two:reading}, nearby_ids:["one", "two"]}
        waitForRendering(panel, 100)
        const titles = []
        const collect = item => {
            if (item instanceof QQC.Label && item.visible && item.font.bold) titles.push(item.text)
            for (const child of item.children) collect(child)
        }
        collect(panel)
        compare(titles.filter(text => text.startsWith("Buds")), ["Buds (1)", "Buds (2)"])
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
