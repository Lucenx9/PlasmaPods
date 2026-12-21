import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "ForgetPair"
    visible: true
    when: windowShown
    width: 335
    height: 562
    property var commands: []
    property var delayed
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push([method, args])
            if (test.delayed) test.delayed.push(callback)
            else callback({isError:false})
        }
    }
    Pods.Diagnostics { id: page; api: bridge; width: test.width - 32; x:16 }
    function select(id, language, removals) {
        bridge.state = {current:id, name:"Pods & <L>", status:"ready", language,
                        device:{levels:[null,null,null]}, keyRemovals:removals}
    }
    function init() {
        commands = []
        delayed = null
        select("first", 1, {})
        waitForRendering(page, 100)
    }
    function openConfirmation() {
        const button = findChild(page, "forgetPair")
        verify(!!button && button.visible)
        mouseClick(button)
        const dialog = findChild(page, "confirmForget")
        tryCompare(dialog, "opened", true)
        return dialog
    }
    function test_cancel_and_switch() {
        const dialog = openConfirmation()
        tryVerify(() => findChild(dialog, "cancelForget").activeFocus)
        keyClick(Qt.Key_Escape)
        tryCompare(dialog, "visible", false)
        openConfirmation()
        select("second", 1, {})
        tryCompare(dialog, "visible", false)
        compare(commands.length, 0)
    }
    function test_restart_cancels_confirmation() {
        bridge.state = Object.assign({}, bridge.state, {revision:42})
        const dialog = openConfirmation()
        const erase = findChild(dialog, "eraseData")
        erase.forceActiveFocus(Qt.TabFocusReason)
        keyPress(Qt.Key_Space)
        verify(erase.pressed)
        bridge.state = Object.assign({}, bridge.state, {revision:1})
        keyRelease(Qt.Key_Space)
        compare(commands, [])
        tryCompare(dialog, "visible", false, 500)
    }

    function test_reconnect_cancels_confirmation() {
        const dialog = openConfirmation()
        bridge.state = Object.assign({}, bridge.state, {status:"offline"})
        tryCompare(dialog, "visible", false)
        select("first", 1, {})
        tryVerify(() => findChild(page, "forgetPair").visible)
        verify(!dialog.visible)
        compare(commands.length, 0)
    }
    function test_confirm_data() { return [{tag:"it", lang:2}, {tag:"en", lang:1}] }
    function test_confirm(data) {
        select("first", data.lang, {})
        const dialog = openConfirmation()
        const caption = findChild(dialog, "forgetName")
        compare(caption.text, "Pods & <L>")
        compare(caption.textFormat, Text.PlainText)
        const remove = findChild(dialog, "eraseData")
        verify(remove.width >= remove.implicitWidth)
        verify(dialog.width <= test.width && dialog.height <= test.height)
        compare(commands.length, 0)
        mouseClick(remove)
        tryCompare(dialog, "visible", false)
        compare(commands, [["SetFor", ["first", "forgetPair", "first"]]])
    }
    function test_delayed_confirmation_data() {
        return [{tag:"current"}, {tag:"restart"}, {tag:"reopen"}, {tag:"retry"}]
    }
    function test_delayed_confirmation(data) {
        delayed = []
        bridge.state = Object.assign({}, bridge.state, {revision:42})
        function erase() {
            const dialog = openConfirmation()
            mouseClick(findChild(dialog, "eraseData"))
            tryCompare(dialog, "visible", false)
        }
        erase()
        if (data.tag === "restart") bridge.state = Object.assign({}, bridge.state, {revision:1})
        if (data.tag === "reopen") {
            page.visible = false
            page.visible = true
        }
        if (data.tag === "retry") {
            erase()
            delayed[1]({isError:true, error:{message:"Could not save settings"}})
            compare(bridge.lastError, "Could not save settings")
        }
        delayed[0]({isError:false, value:"43"})
        const success = bridge.translate("Local settings and battery history deleted.")
        compare(findChild(page, "forgetStatus").text, data.tag === "current" ? success : "")
    }
    function test_pair_names_data() {
        return [
            {tag:"first", id:"one", name:"Buds", expected:"Buds (1)"},
            {tag:"second", id:"two", name:"Buds", expected:"Buds (2)"},
            {tag:"reported", id:"two", name:"Music", expected:"Music (2)"},
            {tag:"different", id:"three", name:"Buds", expected:"Buds"},
            {tag:"plain alias", id:"three", name:"Work", expected:"Other"},
            {tag:"numbered alias", id:"three", name:"Buds (1)", expected:"Other"},
            {tag:"unique", id:"three", name:"Other", expected:"Other"}
        ]
    }
    function test_pair_names(data) {
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Buds"}, {id:"three", name:"Other"},
                       {id:"four", name:"Work"}]
        bridge.state = Object.assign({}, bridge.state, {current:data.id, name:data.name, pairs})
        const dialog = openConfirmation()
        try {
            compare(findChild(dialog, "forgetName").text, data.expected)
            mouseClick(findChild(dialog, "eraseData"))
            compare(commands, [["SetFor", [data.id, "forgetPair", data.id]]])
        } finally {
            dialog.close()
            tryCompare(dialog, "visible", false)
        }
    }
    function test_literal_alias() {
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Buds (1)"},
                       {id:"three", name:"Buds"}, {id:"four", name:"Buds (#1)"}]
        bridge.state = Object.assign({}, bridge.state, {current:"one", name:"Buds", pairs})
        const labels = pairs.map((pair, i) => bridge.pairName(i))
        compare(new Set(labels).size, pairs.length)
        compare(labels[1], "Buds (1)")
        compare(labels[3], "Buds (#1)")
        const dialog = openConfirmation()
        try {
            compare(findChild(dialog, "forgetName").text, labels[0])
        } finally {
            dialog.close()
            tryCompare(dialog, "visible", false)
        }
    }
    function test_retry_only_keys() {
        select("first", 2, {first:"pending"})
        verify(!findChild(page, "forgetPair").enabled)
        select("first", 2, {first:"failed"})
        const retry = findChild(page, "retryKeys")
        tryCompare(retry, "visible", true)
        mouseClick(retry)
        compare(commands, [["SetFor", ["first", "retryKeys", "first"]]])
        select("second", 2, {first:"failed"})
        verify(!retry.visible)
    }
    property Transition fade: Transition { PauseAnimation { duration: 200 } }
    function test_exit_data() {
        return [{tag:"escape"}, {tag:"cancel"}, {tag:"offline"}, {tag:"double"}, {tag:"held"}]
    }
    function test_exit(data) {
        const dialog = openConfirmation()
        const exit = dialog.exit
        dialog.exit = fade
        const erase = findChild(dialog, "eraseData")
        if (data.tag === "held") mousePress(erase)
        if (data.tag === "cancel") mouseClick(findChild(dialog, "cancelForget"))
        else if (data.tag === "double") mouseClick(erase)
        else if (data.tag === "offline") bridge.state = Object.assign({}, bridge.state, {status:"offline"})
        else keyClick(Qt.Key_Escape)
        verify(dialog.visible && !dialog.opened)
        if (data.tag === "held") mouseRelease(erase)
        else mouseClick(erase)
        tryCompare(dialog, "visible", false)
        dialog.exit = exit
        compare(commands, data.tag === "double" ? [["SetFor", ["first", "forgetPair", "first"]]] : [])
    }
}
