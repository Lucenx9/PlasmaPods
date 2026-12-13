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
            vertical: false
        }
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
        for (const n of [0, 7, 86, 100]) {
            button.level = n
            compare(label.text.replace(/\s/g, ""), n + "%")
            verify(label.paintedWidth <= button.width, n + "% exceeds panel width")
            verify(label.paintedHeight <= button.height)
        }
        button.level = -1
        verify(findChild(button, "coppia").visible)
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
