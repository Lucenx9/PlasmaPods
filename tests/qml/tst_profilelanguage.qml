import QtQuick
import QtQuick.Controls as QQC
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "ProfileLanguage"
    when: windowShown
    width: 335
    height: 562
    visible: true

    Pods.Bridge {
        id: bridge
        property var commands: []
        function watch() {}
        function send(key, value) { commands.push([key, value]) }
    }
    Pods.Profiles { id: page; api: bridge; width: parent.width }

    function init() {
        bridge.commands = []
        bridge.state = {status: "ready", current: "demo-0", language: 1,
                        profiles: [{settings: {mode: 2}, app: "org.example.Music"},
                                   {settings: {mode: 3}, app: "org.example.Work"}]}
    }

    function cleanup() { bridge.state = {} }

    function report(app) {
        bridge.state = Object.assign({}, bridge.state, {
            profiles: [{settings: {mode: 2}, app}, bridge.state.profiles[1]]
        })
    }

    function test_edit_after_submit() {
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_X)
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [["profileRule", "1:org.example.Musicx"]])
        keyClick(Qt.Key_Y)
        report("org.example.Musicx")
        compare(rule.text, "org.example.Musicxy")
        keyClick(Qt.Key_Return)
        compare(bridge.commands[1], ["profileRule", "1:org.example.Musicxy"])
    }

    function test_detect_while_editing() {
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Playing"
        findChild(page, "saveRule").clicked()
        findChild(page, "detectApp").clicked()
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        report("org.example.Playing")
        compare(rule.text, "org.example.Playing")
    }

    function test_return_to_original_app() {
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        keyClick(Qt.Key_Return)
        rule.text = "org.example.Music.desktop"
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Y)
        report("org.example.Musicx")
        report("org.example.Music")
        compare(rule.text, "org.example.Music.desktopy")
    }

    function test_removal_after_save() {
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Y)
        keyClick(Qt.Key_Backspace)
        report("org.example.Musicx")
        report(null)
        compare(rule.text, "")
    }

    function test_profile_menu() {
        const picker = page.children.find(child => child instanceof QQC.ComboBox)
        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(picker.popup, "opened", true)
        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Return)
        tryCompare(picker.popup, "visible", false)
        compare(page.slot, 2)
        compare(findChild(page, "appRule").text, "org.example.Work")
        keyClick(Qt.Key_Up)
        compare(page.slot, 1)
    }

    function test_translate_while_editing() {
        const picker = page.children.find(child => child instanceof QQC.ComboBox)
        const rule = findChild(page, "appRule")
        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Down)
        compare(picker.currentText, "Work")
        compare(rule.text, "org.example.Work")
        rule.text = "org.example.Draft"
        bridge.state = Object.assign({}, bridge.state, {language: 2})
        compare(picker.currentText, "Lavoro")
        compare(rule.text, "org.example.Draft")
        compare(bridge.commands.length, 0)
        rule.forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [["profileRule", "2:org.example.Draft"]])

        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Up)
        compare(picker.currentText, "Musica")
        compare(rule.text, "org.example.Music")
    }
}
