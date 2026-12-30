import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "OfflinePairActions"
    when: windowShown
    width: 402
    height: 562
    visible: true
    property var commands: []
    property var delayed
    Pods.Bridge {
        id: bridge
        function watch() {}
        function call(method, args, callback) {
            test.commands.push([method, args])
            if (test.delayed) test.delayed.push(callback)
            else callback({isError:false, value:"ok"})
        }
    }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    function report(ids) {
        bridge.state = {status:"multiple", pairs:ids.map(id => ({id, name:id})),
                        keyRemovals:{one:"failed", two:"failed"}}
    }
    function cleanup() {
        bridge.state = {}
        panel.visible = true
        commands = []
        delayed = null
    }
    function row(i = 0) { return findChild(panel, "offlinePair" + i) }
    function test_hidden_catalog() {
        panel.visible = false
        report(["one"])
        verify(!row())
        panel.visible = true
        const first = row()
        const connect = findChild(first, "connectPair")
        connect.forceActiveFocus(Qt.TabFocusReason)
        keyPress(Qt.Key_Space)
        verify(connect.pressed)
        panel.visible = false
        verify(row() === first, "Keep the row while the panel is hidden")
        verify(!connect.enabled)
        connect.Accessible.pressAction()
        panel.visible = true
        keyRelease(Qt.Key_Space)
        compare(commands, [])

        panel.visible = false
        report(["two"])
        panel.visible = true
        verify(row() === first)
        connect.Accessible.pressAction()
        compare(commands, [["Set", ["select", "two"]]])

        panel.visible = false
        report(["one", "two"])
        verify(!row(), "Defer rebuilding a changed list until it is visible")
        panel.visible = true
        verify(row(1).visible)
        panel.visible = false
        bridge.state = {status:"ready", current:"one", pairs:bridge.state.pairs, device:{}}
        verify(!row())
    }

    function test_hidden_row_limit() {
        const ids = Array.from({length:14}, (_, i) => String(i))
        report(ids)
        const last = row(13)
        verify(last.visible)
        panel.visible = false
        verify(row(13) === last)
        panel.visible = true
        verify(row(13) === last)

        report([...ids, "extra"])
        delayed = []
        findChild(row(14), "connectPair").Accessible.pressAction()
        compare(commands, [["Set", ["select", "extra"]]])
        panel.visible = false
        verify(!row() && !row(14), "Release large lists while hidden")
        panel.visible = true
        const button = findChild(row(14), "connectPair")
        verify(button.visible && !button.enabled)
        delayed[0]({isError:false})
        verify(button.enabled)
    }

    function test_hidden_options_data() {
        return [{tag:"menu"}, {tag:"confirm", confirm:true}, {tag:"reply", confirm:true, accept:true}]
    }
    function test_hidden_options(data) {
        delayed = []
        bridge.state = {status:"multiple", pairs:[{id:"one", name:"Buds"}]}
        const first = row()
        const more = findChild(first, "pairOptions")
        const menu = findChild(more, "pairMenu")
        more.Accessible.pressAction()
        tryCompare(menu, "opened", true)
        if (data.confirm) {
            menu.itemAt(1).Accessible.pressAction()
            const dialog = findChild(first, "confirmForget")
            tryCompare(dialog, "opened", true)
            if (data.accept) mouseClick(findChild(dialog, "eraseData"))
        }
        panel.visible = false
        verify(row() === first)
        tryCompare(menu, "visible", false)
        if (data.confirm) tryCompare(findChild(first, "confirmForget"), "visible", false)
        else verify(!findChild(first, "confirmForget")?.visible)
        panel.visible = true
        if (data.accept) delayed[0]({isError:false})
        verify(!findChild(row(), "forgetStatus")?.visible)
        compare(commands, data.accept ? [["Set", ["forgetPair", "one"]]] : [])
    }
    function test_choose_pair_directly() {
        const pairs = ["Buds", "Pro", "Pro"].map((name, i) => ({id: String(i), name}))
        bridge.state = {status:"multiple", pairs, nearby_ids:["1", "2"], language:2}
        verify(waitForPolish(panel.Window.window))
        verify(panel.contentHeight <= panel.height, "Three pairs should fit without scrolling")
        for (let i = 0; i < pairs.length; i++) {
            const pair = row(i)
            verify(!!pair && pair.visible, "Show each pair before opening any menu")
            verify(!findChild(pair, "forgetPair"))
            verify(!findChild(pair, "confirmForget"))
            verify(!findChild(pair, "retryKeys"))
            const connect = findChild(pair, "connectPair")
            verify(connect.visible && connect.enabled)
            compare(connect.Accessible.name, "Connetti · " + bridge.pairName(i))
            compare(findChild(connect, "pairAction").text, "Connetti")
            connect.Accessible.pressAction()
        }
        compare(commands, pairs.map(pair => ["Set", ["select", pair.id]]))
    }
    function test_reconnect_data() {
        return [{tag:"key"}, {tag:"mouse", mouse:true}, {tag:"refresh", same:true}, {tag:"restart", restart:true},
                {tag:"retry-to-connect", retry:true}, {tag:"action-only", unavailable:true}]
    }
    function test_reconnect(data) {
        function offline(id) {
            bridge.state = {status:"offline", current:id, pairs:[{id, name:id, connected:false}]}
        }
        if (data.retry) bridge.state = {status:"radio", pairs:[]}
        else if (data.unavailable) bridge.state = {status:"unavailable", current:"two", pairs:[{id:"two", name:"two"}]}
        else offline("one")
        if (data.restart) bridge.state = Object.assign({}, bridge.state, {revision:42})
        const button = data.retry ? findChild(panel, "reconnect") : findChild(row(), "connectPair")
        tryVerify(() => button.visible && button.width > 0)
        verify(waitForPolish(panel))
        if (data.mouse) mousePress(button)
        else {
            button.forceActiveFocus(Qt.TabFocusReason)
            keyPress(Qt.Key_Space)
        }
        verify(button.pressed)
        if (data.restart) bridge.state = Object.assign({}, bridge.state, {revision:1})
        else offline(data.same ? "one" : "two")
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        if (data.same) {
            compare(commands, [["SetFor", ["one", "connect", "1"]]])
            return
        }
        compare(commands, [])
        const next = findChild(row(), "connectPair")
        verify(waitForPolish(panel.Window.window))
        mouseClick(next)
        compare(commands, [["SetFor", [data.restart ? "one" : "two", "connect", "1"]]])
    }
    function test_removal_recovery() {
        const original = {status:"multiple", pairs:[{id:"one",name:"Buds"}, {id:"two",name:"Pro"}]}
        bridge.state = Object.assign({}, original, {keyRemovals:{one:"failed"}})
        verify(waitForPolish(panel.Window.window))
        const retry = findChild(row(), "retryKeys")
        mouseClick(retry)
        compare(commands, [["Set", ["retryKeys", "one"]]])
        bridge.state = original
        verify(waitForPolish(panel.Window.window))
        verify(!retry.visible)
        compare(row().height, row(1).height)
    }
    function test_removal_update() {
        const original = {status:"multiple", pairs:[{id:"one",name:"Buds"}]}
        bridge.state = original
        const more = findChild(row(), "pairOptions")
        more.forceActiveFocus(Qt.TabFocusReason)
        more.Accessible.pressAction()
        const menu = findChild(more, "pairMenu")
        tryCompare(menu, "opened", true)
        verify(!findChild(row(), "forgetStatus"))
        bridge.state = Object.assign({}, original, {keyRemovals:{one:"pending"}})
        const forget = menu.itemAt(1)
        verify(forget.visible && !forget.enabled)
        forget.Accessible.pressAction()
        verify(!findChild(row(), "confirmForget").visible)
        verify(findChild(row(), "forgetStatus").visible)
        keyClick(Qt.Key_Escape)
        tryCompare(menu, "visible", false)
        tryVerify(() => more.visualFocus)

        bridge.state = Object.assign({}, original, {keyRemovals:{one:"failed"}})
        keyClick(Qt.Key_Tab)
        const retry = findChild(row(), "retryKeys")
        verify(retry.activeFocus && retry.visualFocus)
        keyClick(Qt.Key_Space)
        compare(commands, [["Set", ["retryKeys", "one"]]])
    }
    function test_pending_removals_data() {
        return [{tag:"erase", key:"forgetPair"}, {tag:"disable", key:"forget", successFirst:true},
                {tag:"keys", key:"retryKeys"}, {tag:"retry", key:"retryKeys", same:true}]
    }
    function test_pending_removals(data) {
        delayed = []
        report(["pair:one", "pair:two"])
        bridge.send(data.key, "pair:one")
        bridge.send(data.key, data.same ? "pair:one" : "pair:two")
        const ok = {isError:false, value:"ok"}
        if (data.successFirst) delayed[1](ok)
        delayed[0]({isError:true, error:{message:"Could not save settings"}})
        if (!data.successFirst) delayed[1](ok)
        compare(findChild(panel, "commandError").text, data.same ? "" : bridge.translate("Could not save settings"))
    }
    function test_idle_focus() {
        report(["one","two"])
        const retry = findChild(row(), "retryKeys")
        retry.forceActiveFocus(Qt.TabFocusReason)
        verify(retry.activeFocus)
        verify(retry.visualFocus)
        report(["two","three"])
        verify(retry.activeFocus)
        verify(retry.visualFocus)
        keyClick(Qt.Key_Space)
        compare(commands, [["Set", ["retryKeys", "two"]]])
    }
    function test_reuse_data() {
        return [{tag:"retry-key", retry:true}, {tag:"retry-mouse", retry:true, mouse:true},
                {tag:"options-key"}, {tag:"options-mouse", mouse:true},
                {tag:"connect-key", connect:true}, {tag:"connect-mouse", connect:true, mouse:true},
                {tag:"refresh", retry:true, refresh:true}]
    }
    function test_reuse(data) {
        report(["one","two"])
        const button = findChild(row(), data.retry ? "retryKeys" : data.connect ? "connectPair" : "pairOptions")
        tryVerify(() => button.visible && button.width > 0)
        waitForRendering(panel, 100)
        const menu = findChild(row(), "pairMenu")
        if (data.mouse) mousePress(button)
        else {
            button.forceActiveFocus(Qt.TabFocusReason)
            keyPress(Qt.Key_Space)
        }
        verify(button.pressed)
        // A catalog refresh can replace a row without changing the pair count.
        report(data.refresh ? ["one","two"] : ["two","three"])
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        if (data.refresh) {
            compare(commands, [["Set", ["retryKeys", "one"]]])
            return
        }
        compare(commands, [])
        verify(!menu.visible)
        mouseClick(button)
        if (data.retry || data.connect) compare(commands, [["Set", [data.retry ? "retryKeys" : "select", "two"]]])
        else {
            tryCompare(menu, "opened", true)
            compare(menu.itemAt(1).Accessible.name, bridge.translate("Forget pair…") + " · two")
            menu.close()
            tryCompare(menu, "visible", false)
        }
    }

    function test_last_menu_keeps_its_pair_visible() {
        const pairs = Array.from({length:14}, (_, i) => ({id:String(i), name:"Buds"}))
        bridge.state = {status:"multiple", pairs, nearby_ids:["13"]}
        const more = findChild(row(13), "pairOptions")
        const menu = findChild(more, "pairMenu")
        more.forceActiveFocus(Qt.TabFocusReason)
        tryVerify(() => more.mapToItem(panel, 0, more.height).y <= panel.height && panel.contentY > 0)
        keyClick(Qt.Key_Space)
        tryCompare(menu, "opened", true)
        const last = menu.itemAt(1)
        const name = findChild(row(13), "pairName")
        verify(last.mapToItem(panel, 0, last.height).y <= name.mapToItem(panel, 0, 0).y,
               "An open menu must not cover the name of its pair")
        keyClick(Qt.Key_Escape)
        tryCompare(menu, "visible", false)
    }

    property Transition fade: Transition { PauseAnimation { duration: 150 } }
    function test_menu_data() {
        return [{tag:"restart", restart:true}, {tag:"reorder", reorder:true}, {tag:"cancel"}, {tag:"forget", forget:true}]
    }
    function test_menu(data) {
        const pairs = [{id:"one",name:"Buds"}, {id:"two",name:"Buds"}]
        bridge.state = {status:"multiple", pairs, revision:42}
        const more = findChild(row(1), "pairOptions")
        const menu = findChild(more, "pairMenu")
        const connect = findChild(row(1), "connectPair")
        const rest = String(connect.background.color)
        more.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(menu, "opened", true)
        verify(!menu.itemAt(0).visible)
        verify(!findChild(row(1), "confirmForget"))
        verify(String(connect.background.color) !== rest, "Keep the menu’s pair highlighted")
        if (data.reorder || data.restart) {
            menu.exit = fade
            const item = menu.itemAt(1)
            mousePress(item)
            verify(item.pressed)
            bridge.state = {status:"multiple", pairs:data.reorder ? pairs.reverse() : pairs, revision:data.restart ? 1 : 43}
            mouseRelease(item)
            item.Accessible.pressAction()
        } else if (data.forget) {
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Return)
            const dialog = findChild(row(1), "confirmForget")
            verify(!findChild(row(), "confirmForget"))
            tryCompare(dialog, "opened", true)
            compare(findChild(dialog, "forgetName").text, "Buds (2)")
            verify(findChild(dialog, "cancelForget").activeFocus)
            compare(commands, [])
            mouseClick(findChild(dialog, "eraseData"))
            tryCompare(dialog, "visible", false)
        } else keyClick(Qt.Key_Escape)
        tryCompare(menu, "visible", false)
        verify(!findChild(row(1), "confirmForget")?.visible)
        if (!data.restart && !data.reorder) tryVerify(() => more.visualFocus)
        compare(commands, data.forget ? [["Set", ["forgetPair", "two"]]] : [])
    }

    function test_menu_after_skipped_session() {
        const pairs = [{id:"one",name:"Buds"}, {id:"two",name:"Pro"}]
        bridge.state = {status:"multiple", pairs, nearby_ids:["one"], revision:42, sessionRevision:10}
        const more = findChild(row(), "pairOptions")
        more.Accessible.pressAction()
        const menu = findChild(more, "pairMenu")
        tryCompare(menu, "opened", true)
        verify(waitForPolish(panel.Window.window))
        const disable = menu.itemAt(0)
        const point = disable.mapToItem(test, disable.width / 2, disable.height / 2)
        mousePress(disable)
        verify(disable.pressed)
        // Wait skipped a connection and disconnection between identical lists.
        bridge.state = Object.assign({}, bridge.state, {revision:45, sessionRevision:44})
        mouseRelease(test, point.x, point.y)
        compare(commands, [])
        tryCompare(menu, "visible", false)
    }

    function test_connect_revision_data() {
        return [{tag:"reply-first"}, {tag:"state-first", stateFirst:true}, {tag:"restart", restart:true}]
    }
    function test_connect_revision(data) {
        delayed = []
        const pairs = [{id:"one",name:"A"}, {id:"two",name:"B"}]
        function reportRevision(revision) {
            bridge.state = {status:"multiple", pairs, revision}
        }
        reportRevision(42)
        const first = findChild(row(), "connectPair")
        const second = findChild(row(1), "connectPair")
        first.Accessible.pressAction()
        if (data.stateFirst) reportRevision(44)
        else delayed[0]({isError:false, value:"44"})
        compare(findChild(first, "pairAction").text, bridge.translate("Connecting…"))
        verify(!second.enabled)
        if (data.stateFirst) delayed[0]({isError:false, value:"44"})
        else {
            reportRevision(43)
            second.Accessible.pressAction()
            compare(commands, [["Set", ["select","one"]]])
            reportRevision(data.restart ? 1 : 45)
        }
        verify(second.enabled)
        second.Accessible.pressAction()
        compare(commands, [["Set", ["select","one"]], ["Set", ["select","two"]]])
    }

    function test_connect_retry_data() {
        return [{tag:"restart"}, {tag:"switch", switched:true},
                {tag:"hidden restart", hidden:true}, {tag:"hidden switch", hidden:true, switched:true}]
    }
    function test_connect_retry(data) {
        delayed = []
        const pairs = [{id:"one",name:"A"}, {id:"two",name:"B"}]
        bridge.state = {status:"multiple", pairs, revision:42}
        const first = findChild(row(), "connectPair")
        const second = findChild(row(1), "connectPair")
        first.Accessible.pressAction()
        verify(!second.enabled)
        if (data.hidden) panel.visible = false
        bridge.state = data.switched ? {status:"offline", current:"two", pairs, revision:43} :
            {status:"multiple", pairs, revision:1}
        if (data.hidden) panel.visible = true
        verify(findChild(row(1), "connectPair") === second)
        verify(second.enabled)
        second.Accessible.pressAction()
        delayed[0]({isError:false})
        verify(!second.enabled)
        delayed[1]({isError:true,error:{message:"Connection timed out"}})
        verify(second.enabled)
        compare(findChild(panel, "commandError").text, bridge.translate("Connection timed out"))
        second.Accessible.pressAction()
        delayed[2]({isError:false})
        compare(findChild(panel, "commandError").text, "")
        const retry = data.switched ? ["SetFor", ["two", "connect", "1"]] : ["Set", ["select","two"]]
        compare(commands, [["Set", ["select","one"]], retry, retry])
    }
}
