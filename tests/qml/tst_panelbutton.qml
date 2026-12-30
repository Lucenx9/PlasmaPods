import QtQuick
import QtQuick.Layouts
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "PanelButton"
    when: windowShown
    width: 180
    height: 180
    visible: true

    GridLayout {
        id: panel
        property int thickness: 42
        width: button.vertical ? thickness : 180
        height: button.vertical ? 180 : thickness

        Pods.PanelButton {
            id: button
            // Qt Quick Test cannot mark a key event as a repeat.
            property bool repeating: false
            function isRepeat(event) { return repeating }
            vertical: false
        }
    }

    Item { id: other; focus: true }
    SignalSpy { id: activated; target: button; signalName: "clicked" }

    function test_activation_data() {
        return [
            {tag: "Return", key: Qt.Key_Return},
            {tag: "Enter", key: Qt.Key_Enter},
            {tag: "Space", key: Qt.Key_Space},
            {tag: "accessible", key: 0},
            {tag: "mouse", key: -1}
        ]
    }
    function test_activation(data) {
        activated.clear()
        button.forceActiveFocus(Qt.TabFocusReason)
        verify(button.activeFocus)
        compare(button.background.border.width, 2)
        if (data.key === -1) mouseClick(button)
        else if (data.key) keyClick(data.key)
        else button.Accessible.pressAction()
        compare(activated.count, 1)
    }

    function test_held_key_activates_once_data() {
        return [{tag: "Return", key: Qt.Key_Return}, {tag: "Enter", key: Qt.Key_Enter}, {tag: "Space", key: Qt.Key_Space}]
    }
    function test_held_key_activates_once(data) {
        activated.clear()
        button.forceActiveFocus(Qt.TabFocusReason)
        keyPress(data.key)
        button.repeating = true
        for (let i = 0; i < 3; i++) {
            keyRelease(data.key)
            keyPress(data.key)
        }
        button.repeating = false
        compare(activated.count, data.key === Qt.Key_Space ? 0 : 1)
        keyRelease(data.key)
        compare(activated.count, 1)
    }

    function test_held_space_ignores_a_new_focus() {
        activated.clear()
        other.forceActiveFocus()
        keyPress(Qt.Key_Space)
        button.forceActiveFocus()
        button.repeating = true
        keyRelease(Qt.Key_Space)
        keyPress(Qt.Key_Space)
        button.repeating = false
        verify(!button.pressed)
        keyRelease(Qt.Key_Space)
        compare(activated.count, 0)
    }

    function test_percentage_fits_the_original_slot() {
        button.vertical = false
        panel.thickness = 32
        waitForPolish(panel)
        const label = findChild(button, "batteryPercentage")
        const icon = findChild(button, "coppia")
        for (const n of [0, 7, 86, 100]) {
            button.level = n
            compare(label.text, n + "%")
            verify(label.visible && !icon.visible)
            compare(button.width, 32)
            verify(label.paintedWidth <= 32)
        }
        button.level = -1
        verify(!label.visible && icon.visible)
    }

    function test_vertical_percentage_fits_thin_panel() {
        button.vertical = true
        panel.thickness = 18
        waitForPolish(panel)
        compare(button.width, 18)
        const label = findChild(button, "batteryPercentage")
        const icon = findChild(button, "coppia")
        for (const n of [0, 7, 86, 100]) {
            button.level = n
            compare(label.text.replace(/\s/g, ""), n + "%")
            verify(label.visible && !icon.visible)
            verify(label.paintedWidth <= button.width, n + "% exceeds panel width")
            verify(label.paintedHeight <= button.height)
        }
        button.level = -1
        verify(!label.visible && icon.visible)
    }

    function test_compact_size_data() {
        return [
            {tag: "horizontal", vertical: false, thickness: 42, icon: 22},
            {tag: "vertical", vertical: true, thickness: 42, icon: 22},
            {tag: "thin", vertical: false, thickness: 18, icon: 18}
        ]
    }

    function test_compact_size(data) {
        panel.thickness = data.thickness
        button.vertical = data.vertical
        waitForPolish(panel)
        compare(button.width, data.vertical ? data.thickness : 32)
        compare(button.height, data.vertical ? 32 : data.thickness)
        const icon = findChild(button, "coppia")
        compare(icon.width, data.icon)
        compare(icon.height, data.icon)
    }
}
