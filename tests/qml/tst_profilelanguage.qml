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
        state: ({status: "ready", current: "demo-0", language: 1,
                 profiles: [{settings: {mode: 2}, app: "org.example.Music"},
                            {settings: {mode: 3}, app: "org.example.Work"}]})
    }
    Pods.Profiles { id: page; api: bridge; width: parent.width }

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
