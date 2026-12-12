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
