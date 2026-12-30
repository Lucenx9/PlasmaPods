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
    SignalSpy { id: middleActivated; target: button; signalName: "middleClicked" }
    SignalSpy { id: scrolled; target: button; signalName: "volumeScrolled" }

    function init() {
        button.scrollEnabled = false
        button.wheelSession = -1
        button.middleGuard = ""
        activated.clear()
        middleActivated.clear()
        scrolled.clear()
    }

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

    function wheel(dx, dy) {
        mouseWheel(button, button.width / 2, button.height / 2, dx, dy)
    }

    function test_wheel_accumulates_notches_and_reverses() {
        wheel(0, 120)
        compare(scrolled.count, 0)
        button.scrollEnabled = true
        button.wheelSession = 1
        // Fractional touchpad events combine to one notch.
        wheel(0, 50)
        wheel(0, 50)
        compare(scrolled.count, 0)
        wheel(0, 20)
        compare(scrolled.count, 1)
        compare(scrolled.signalArguments[0][0], 1)
        // Multiple notches in one event emit the combined step count.
        wheel(0, 240)
        compare(scrolled.count, 2)
        compare(scrolled.signalArguments[1][0], 2)
        // Reversing direction clears partial accumulation instead of fighting it.
        wheel(0, 70)
        wheel(0, -120)
        compare(scrolled.count, 3)
        compare(scrolled.signalArguments[2][0], -1)
        // Independent horizontal wheel works after idle and matches Plasma's sign convention (-angleDelta.x).
        wait(350)
        wheel(-120, 0)
        compare(scrolled.count, 4)
        compare(scrolled.signalArguments[3][0], 1)
        wheel(120, 0)
        compare(scrolled.count, 5)
        compare(scrolled.signalArguments[4][0], -1)
        // Session or availability changes clear partial accumulation.
        wheel(0, 70)
        button.wheelSession = 2
        wheel(0, 60)
        compare(scrolled.count, 5)
        wheel(0, 60)
        compare(scrolled.count, 6)
        compare(scrolled.signalArguments[5][0], 1)
        wheel(0, 70)
        button.scrollEnabled = false
        button.scrollEnabled = true
        wheel(0, 60)
        compare(scrolled.count, 6)
    }

    function test_middle_click_and_guard() {
        const cx = button.width / 2
        const cy = button.height / 2
        button.middleGuard = "1:mode:2"
        mouseClick(button, cx, cy, Qt.MiddleButton)
        compare(middleActivated.count, 1)
        compare(activated.count, 0)
        mouseClick(button, cx, cy, Qt.LeftButton)
        compare(activated.count, 1)
        compare(middleActivated.count, 1)
        // A state change while middle button is held cancels activation, even if it reverts.
        mousePress(button, cx, cy, Qt.MiddleButton)
        button.middleGuard = "1:mode:3"
        button.middleGuard = "1:mode:2"
        mouseRelease(button, cx, cy, Qt.MiddleButton)
        compare(middleActivated.count, 1)
        // Releasing outside cancels too.
        mousePress(button, cx, cy, Qt.MiddleButton)
        mouseMove(button, -20, -20)
        mouseRelease(button, -20, -20, Qt.MiddleButton)
        compare(middleActivated.count, 1)
        // A fresh middle-click works again.
        mouseClick(button, cx, cy, Qt.MiddleButton)
        compare(middleActivated.count, 2)
    }

    // Simulate Plasma 6.3's hidden system tray PlasmoidItem/AbstractItem forwarding.
    function findTrayMouseArea(item) {
        for (let i = 0; i < item.children.length; i++) {
            const child = item.children[i]
            if (child instanceof MouseArea && child.enabled && child.width === item.width && child.height === item.height)
                return child
        }
        return null
    }

    function test_hidden_tray_forwarding() {
        const area = findTrayMouseArea(button)
        verify(area !== null)
        // Mirror Plasma 6.3's AbstractItem + PlasmoidItem hidden-layout forwarding.
        const overlay = Qt.createQmlObject(`
            import QtQuick
            MouseArea {
                property var targetArea
                z: 10
                anchors.fill: parent
                acceptedButtons: Qt.AllButtons
                onPressed: mouse => { if (targetArea && mouse.button !== Qt.RightButton) targetArea.onPressed(mouse) }
                onClicked: mouse => { if (targetArea && mouse.button !== Qt.RightButton) targetArea.clicked(mouse) }
                onWheel: wheel => {
                    if (targetArea) targetArea.wheel(wheel)
                    wheel.accepted = false
                }
            }
        `, button)
        overlay.targetArea = area
        try {
            const cx = button.width / 2
            const cy = button.height / 2
            // Forwarded left-click (ready and offline) opens the popup and never runs middleClicked.
            for (const guard of ["1:mode:3", ""]) {
                button.middleGuard = guard
                mouseClick(overlay, cx, cy, Qt.LeftButton)
                verify(!area.held)
            }
            compare(activated.count, 2)
            compare(middleActivated.count, 0)

            // Forwarded middle-click works and clears held even though hidden tray omits release.
            button.middleGuard = "1:mode:3"
            mouseClick(overlay, cx, cy, Qt.MiddleButton)
            verify(!area.held)
            compare(middleActivated.count, 1)

            // Forwarded middle-press cancels if middleGuard changes before release/click.
            mousePress(overlay, cx, cy, Qt.MiddleButton)
            verify(area.held)
            button.middleGuard = "1:mode:2"
            mouseRelease(overlay, cx, cy, Qt.MiddleButton)
            verify(!area.held)
            compare(middleActivated.count, 1)

            // Hidden tray calls mouseArea.wheel(wheel) and then rejects the event so it passes underneath.
            // Because wheel handling lives in WheelHandler (not MouseArea), the step is delivered once.
            button.scrollEnabled = true
            wheel(0, 120)
            compare(scrolled.count, 1)
            compare(scrolled.signalArguments[0][0], 1)
        } finally {
            overlay.destroy()
        }
    }
}
