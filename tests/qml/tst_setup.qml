import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "Setup"
    when: windowShown
    visible: true
    width: 335
    height: 562

    ToggleBridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }
    Component { id: popup; Pods.Panel { api: bridge; width: implicitWidth; height: implicitHeight } }

    property int revision: 0
    function report(changes = {}) {
        const model = {number: "A3063", name: "AirPods Pro 3", controls: ["mode", "level"]}
        const device = {model, settings: {mode: 2}, pendingEdits: {}, levels: [80, 90, 60], charging: []}
        const state = {status: "ready", current: "a", pairs: [{id: "a", name: "Buds"}], savedControls: {},
                       modes: [1, 2, 3, 4], device, volume: 50, setup: true, revision: ++revision}
        bridge.publish(test, Object.assign(state, changes))
    }
    function item(name) { return findChild(panel, name) }
    function press(name) {
        tryVerify(() => item(name).visible && item(name).width > 0)
        waitForRendering(panel, 250)
        mouseClick(item(name))
    }
    function openPage() {
        press("openSetup")
        tryVerify(() => item("finishSetup").visible)
    }

    function init() {
        revision = 0
        bridge.commands = []
        bridge.replies = []
        report()
    }
    function cleanup() {
        panel.preferences = false
        panel.store = null
        bridge.publish(test, {status: "offline"})
    }

    function test_offer_leaves_the_controls_usable() {
        verify(item("setupOffer").visible)
        verify(item("gauge0").visible)
        verify(item("mode3").visible && item("mode3").enabled)
        compare(bridge.commands.length, 0)
    }

    function test_offer_adds_no_scrolling() {
        const overflow = () => Math.max(0, panel.contentHeight - panel.implicitHeight)
        // A first install from the KDE Store can show the DNF warning at the same time.
        panel.store = {updatesIncomplete: true}
        const controls = ["mode", "level", "conversation"]
        const device = {model: {number: "A3063", controls}, settings: {mode: 2}, levels: [80, 90, 60], charging: []}
        report({device})
        waitForRendering(panel, 250)
        verify(panel.contentHeight > 562)
        const offered = overflow()
        report({device, setup: false})
        waitForRendering(panel, 250)
        verify(panel.implicitHeight <= 562)
        verify(offered <= overflow() + 1, offered + " px hidden with the offer, " + overflow() + " without")
    }

    // The popup can be created after the service has already answered.
    function test_offer_in_a_new_popup_data() {
        return [{tag: "offered", setup: true}, {tag: "answered", setup: false},
                {tag: "microphone", setup: true, hdMic: "active"}]
    }
    function test_offer_in_a_new_popup(data) {
        report({setup: data.setup, hdMic: data.hdMic})
        failOnWarning(/Binding loop/)
        const created = createTemporaryObject(popup, test)
        waitForRendering(created, 250)
        compare(findChild(created, "setupOffer").visible, data.setup)
        compare(created.height, Math.ceil(created.contentHeight))
    }

    function test_offer_hidden_data() {
        return [
            {tag: "answered", state: {setup: false}},
            {tag: "older service", state: {setup: undefined}},
            {tag: "disconnected", state: {status: "offline"}},
            {tag: "unknown model", state: {device: {levels: [], charging: [], settings: {}}}}
        ]
    }
    function test_offer_hidden(data) {
        report(data.state)
        tryVerify(() => !item("setupOffer").visible)
    }

    function test_decline_data() {
        return [{tag: "saved"}, {tag: "failed", failed: true}]
    }
    function test_decline(data) {
        press("declineSetup")
        compare(bridge.commands, [["a", "setup", "0"]])
        verify(!item("setupOffer").visible)
        if (data.failed) {
            bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
            verify(item("setupOffer").visible, "An unsaved answer can be given again")
            verify(item("commandError").visible)
            return
        }
        bridge.replies[0]({isError: false, value: "2"})
        verify(!item("setupOffer").visible, "The offer returned before the new state")
        report({setup: false})
        verify(!item("setupOffer").visible)
    }

    function test_page_choices_and_finish() {
        openPage()
        verify(!item("lidPopup").enabled && !item("autoConnect").enabled)
        for (const key of ["exportBattery", "proximity"]) {
            compare(item(key).checked, false, key)
            item(key).clicked()
        }
        compare(bridge.commands, [["a", "exportBattery", "1"], ["a", "proximity", "1"]])
        for (const reply of bridge.replies) reply({isError: false, value: "2"})
        report({exportBattery: true, proximity: true})
        tryVerify(() => item("lidPopup").enabled && item("autoConnect").enabled)
        item("finishSetup").clicked()
        compare(bridge.commands[2], ["a", "setup", "0"])
        verify(!panel.preferences)
        verify(!item("setupOffer").visible)
    }

    // A KWallet prompt can close the popup before the remaining choices are made.
    function test_closing_the_popup_keeps_the_offer() {
        openPage()
        panel.preferences = false
        verify(item("setupOffer").visible)
        compare(bridge.commands.length, 0)
    }

    function test_back_returns_to_the_panel() {
        openPage()
        compare(item("preferences").Accessible.name, bridge.translate("Back"))
        item("preferences").clicked()
        verify(!panel.preferences)
        verify(item("setupOffer").visible)
    }

    function test_unsupported_options_are_hidden() {
        const model = {number: "A2096", name: "AirPods Max 1", controls: ["mode"]}
        report({device: {model, headphones: true, settings: {}, levels: [80], charging: []}})
        openPage()
        verify(item("exportBattery").visible)
        verify(!item("proximity").visible)
    }

    function test_page_shows_only_the_setup_options() {
        openPage()
        for (const key of ["exportBattery", "proximity", "lidPopup", "autoConnect"]) verify(item(key).visible, key)
        for (const key of ["indicator", "popup", "alerts", "osd"]) verify(!item(key).visible, key)
        item("preferences").clicked()
        openSettings("Desktop")
        for (const key of ["indicator", "popup", "alerts", "osd", "exportBattery"]) verify(item(key).visible, key)
        verify(!item("finishSetup").visible && !item("proximity").visible)
    }

    function test_service_restart_returns_to_the_offer() {
        openPage()
        const battery = item("exportBattery")
        battery.clicked()
        compare(bridge.commands, [["a", "exportBattery", "1"]])
        verify(battery.checked && battery.pending)
        bridge.publish(test, {status: "starting"})
        verify(!panel.preferences)
        revision = 0
        report()
        verify(item("setupOffer").visible)
        openPage()
        verify(!item("exportBattery").checked, "An unanswered choice outlived its service")
    }

    function test_keyboard() {
        tryVerify(() => item("openSetup").width > 0)
        item("openSetup").forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryVerify(() => item("finishSetup").visible)
        tryVerify(() => item("preferences").activeFocus)
        item("finishSetup").forceActiveFocus(Qt.TabFocusReason)
        tryVerify(() => {
            const viewport = panel.contentItem.parent
            const y = item("finishSetup").mapToItem(viewport, 0, 0).y
            return y >= 0 && y + item("finishSetup").height <= viewport.height
        })
        keyClick(Qt.Key_Space)
        verify(!panel.preferences)
        tryVerify(() => item("preferences").activeFocus)
    }

    function openSettings(page) {
        panel.preferences = true
        item("open" + page).clicked()
    }
    function test_choice_follows_to_the_settings_page_data() {
        return [{tag: "exportBattery", page: "Desktop"}, {tag: "proximity", page: "Nearby"}]
    }
    // Wait can still be behind the reply when another page shows the same switch.
    function test_choice_follows_to_the_settings_page(data) {
        openPage()
        item(data.tag).clicked()
        bridge.replies[0]({isError: false, value: "9"})
        item("finishSetup").clicked()
        openSettings(data.page)
        tryVerify(() => item(data.tag).visible && item(data.tag).checked, 500, "The settings page lost the choice")
        item(data.tag).clicked()
        compare(bridge.commands[2], ["a", data.tag, "0"])
    }

    // An assistive tool can leave a page without moving the focus off its switch.
    function test_hidden_switch_ignores_keys() {
        openSettings("Desktop")
        tryVerify(() => item("alerts").visible && item("alerts").width > 0)
        item("alerts").forceActiveFocus(Qt.TabFocusReason)
        item("preferences").clicked()
        item("preferences").clicked()
        verify(!panel.preferences)
        item("openSetup").clicked()
        verify(item("finishSetup").visible && !item("alerts").visible)
        keyClick(Qt.Key_Space)
        compare(bridge.commands.length, 0)
    }

    function test_hidden_offer_ignores_keys_data() {
        return [{tag: "openSetup"}, {tag: "declineSetup"}]
    }
    function test_hidden_offer_ignores_keys(data) {
        tryVerify(() => item(data.tag).width > 0)
        item(data.tag).forceActiveFocus(Qt.TabFocusReason)
        report({status: "offline"})
        keyClick(Qt.Key_Space)
        compare(bridge.commands.length, 0)
        verify(!panel.preferences)
    }

    function test_held_press_ends_with_the_session_data() {
        return [{tag: "service restart", restart: true}, {tag: "pair switch"}]
    }
    function test_held_press_ends_with_the_session(data) {
        for (const name of ["openSetup", "declineSetup"]) {
            report({revision: revision = 10})
            const button = item(name)
            tryVerify(() => button.visible && button.width > 0)
            button.forceActiveFocus(Qt.TabFocusReason)
            keyPress(Qt.Key_Space)
            verify(button.activeFocus && button.pressed, name)
            if (data.restart) report({revision: revision = 1})
            else report({current: "b", pairs: [{id: "a", name: "Buds"}, {id: "b", name: "Max"}]})
            keyRelease(Qt.Key_Space)
            compare(bridge.commands.length, 0, name)
            verify(!panel.preferences, name)
        }
    }

    // Wait can skip every state between two ready services.
    function test_restart_closes_the_page() {
        report({revision: revision = 10})
        openPage()
        report({revision: revision = 1, setup: undefined})
        verify(!panel.preferences, "The page stayed open on an older service")
        verify(!item("setupOffer").visible)
    }

    // The answer belongs to the app, so choosing another pair must not hide its failure.
    function test_failed_answer_survives_a_pair_switch_data() {
        return [{tag: "before the switch", steps: 0}, {tag: "during the switch", steps: 1}, {tag: "after the switch", steps: 2}]
    }
    function test_failed_answer_survives_a_pair_switch(data) {
        const pairs = [{id: "a", name: "Buds"}, {id: "b", name: "Max"}]
        press("declineSetup")
        const steps = [{status: "starting", current: "b", pairs}, {current: "b", pairs}]
        for (const step of steps.slice(0, data.steps)) report(step)
        verify(!item("setupOffer").visible, "The offer returned before the reply")
        bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        for (const step of steps.slice(data.steps)) report(step)
        tryVerify(() => item("setupOffer").visible)
        compare(item("commandError").text, bridge.translate("Could not save settings"))
        // A new service has not failed to save anything.
        report({revision: revision = 1})
        verify(!item("commandError").visible, "The failure outlived its service")
    }

    function test_restart_drops_the_answer() {
        report({revision: revision = 10})
        press("declineSetup")
        report({revision: revision = 1})
        verify(item("setupOffer").visible)
        bridge.replies[0]({isError: true, error: {message: "Could not save settings"}})
        verify(!item("commandError").visible, "A stopped service reported an error to the new one")
    }
}
