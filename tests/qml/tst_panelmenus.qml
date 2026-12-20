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

    function report(id, savedControls) {
        bridge.state = {status:"ready", current:id, savedControls, hdMic:"active", device:{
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
    function test_restart_data() {
        return [{tag:"toggle", name:"conversation", menu:"toggleOptions"},
                {tag:"microphone", name:"micPicker", menu:"micOptions"}]
    }
    function test_restart(data) {
        commands = []
        report("first")
        bridge.state = Object.assign({}, bridge.state, {revision:42})
        panel.preferences = data.name !== "conversation"
        const button = findChild(panel, data.name)
        const menu = findChild(button, data.menu)
        openMenu(button, menu)
        bridge.state = Object.assign({}, bridge.state, {revision:1})
        tryCompare(menu, "visible", false, 500)
        compare(commands, [])
    }

    function test_switch_data() {
        const rows = [
            {tag:"conversation", name:"conversation", index:0, key:"conversation", value:"1"},
            {tag:"disable", name:"conversation", index:1, key:"conversation", value:"0"},
            {tag:"personal", name:"personal", index:0, key:"personal", value:"1"},
            {tag:"saved", name:"personal", index:1, key:"remember.personal", value:"0", savedControls:{}},
            {tag:"side", name:"micPicker", index:2, key:"microphone", value:"2"},
            {tag:"hd", name:"micPicker", index:4, key:"hdMic", value:"0"}
        ]
        const accessible = rows.map(row => Object.assign({}, row, {
            tag:row.tag + "-accessible", accessible:true
        }))
        return rows.concat(accessible)
    }
    function activate(item, accessible) {
        if (accessible) item.Accessible.pressAction()
        else mouseClick(item)
    }
    function test_switch(data) {
        commands = []
        report("first")
        panel.preferences = data.name !== "conversation"
        const button = findChild(panel, data.name)
        const menu = findChild(button, data.name === "micPicker" ? "micOptions" : "toggleOptions")
        menu.exit = fade
        openMenu(button, menu)
        const item = menu.itemAt(data.index)
        verify(item.visible && item.enabled)
        if (data.tag === "disable") {
            const pause = findChild(panel, "pause")
            const center = pause.mapToItem(menu.parent, pause.width / 2, pause.height / 2)
            const itemCenter = item.mapToItem(menu.parent, item.width / 2, item.height / 2)
            menu.x += center.x - itemCenter.x
            menu.y += center.y - itemCenter.y
            verify(waitForPolish(menu.contentItem))
            const hit = item.mapToItem(pause, item.width / 2, item.height / 2)
            verify(pause.contains(hit))
        }
        report("second", data.savedControls)
        verify(menu.visible && !menu.opened)
        activate(item, data.accessible)
        tryCompare(menu, "visible", false)
        compare(commands, [])
        if (data.name !== "conversation") verify(findChild(panel, "openAudio").visible)

        openMenu(button, menu)
        activate(menu.itemAt(data.index), data.accessible)
        tryCompare(menu, "visible", false)
        compare(commands, [["second", data.key, data.value]])
    }
}
