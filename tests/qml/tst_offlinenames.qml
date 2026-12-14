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
    property int calls: 0

    Pods.Bridge {
        id: bridge
        function watch() {}
        function send(key, value) { test.calls++ }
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
        const label = toggle.contentItem.children.find(item => item.text === toggle.text)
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
        compare(calls, 0)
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
        compare(calls, 0)
        compare(button.Accessible.name, bridge.translate("Disable proximity") + " · " + name)
    }
}
