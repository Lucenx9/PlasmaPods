import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "PanelMenus"
    when: windowShown
    width: 402
    height: 562
    visible: true
    property var commands: []
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push(args)
            callback({isError:false})
        }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    property Transition fade: Transition { PauseAnimation { duration: 150 } }

    function report(id) {
        bridge.state = {status:"ready", current:id, hdMic:"active", device:{
            levels:[60,40,50], charging:[false,false,false], settings:{microphone:0},
            model:{name:"Buds", number:"A3048", controls:["microphone","conversation","personal"]}
        }}
    }
    function openMenu(button, menu) {
        if (panel.preferences) findChild(panel, "openAudio").clicked()
        tryVerify(() => button.visible && button.enabled && button.width > 0)
        verify(waitForPolish(panel))
        button.clicked()
        tryCompare(menu, "opened", true)
        verify(waitForPolish(menu.contentItem))
    }
    function test_restart() {
        commands = []
        report("first")
        bridge.state = Object.assign({}, bridge.state, {revision:42})
        panel.preferences = true
        const button = findChild(panel, "micPicker")
        const menu = findChild(button, "micOptions")
        openMenu(button, menu)
        bridge.state = Object.assign({}, bridge.state, {revision:1})
        tryCompare(menu, "visible", false, 500)
        compare(commands, [])
    }

    function test_switch_data() {
        return [{tag:"side"}, {tag:"side-accessible", accessible:true}]
    }
    function activate(item, accessible) {
        if (accessible) item.Accessible.pressAction()
        else mouseClick(item)
    }
    function test_switch(data) {
        commands = []
        report("first")
        panel.preferences = true
        const button = findChild(panel, "micPicker")
        const menu = findChild(button, "micOptions")
        menu.exit = fade
        openMenu(button, menu)
        const item = menu.itemAt(2)
        verify(item.visible && item.enabled)
        report("second")
        verify(menu.visible && !menu.opened)
        activate(item, data.accessible)
        tryCompare(menu, "visible", false)
        compare(commands, [])
        verify(findChild(panel, "openAudio").visible)

        openMenu(button, menu)
        activate(menu.itemAt(2), data.accessible)
        tryCompare(menu, "visible", false)
        compare(commands, [["second", "microphone", "2"]])
    }
}
