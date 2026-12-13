import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "DesktopToggles"
    when: windowShown
    visible: true
    width: 335
    height: 562

    Pods.Bridge { id: bridge }
    Pods.Desktop { id: page; api: bridge; x: 16; width: parent.width - 32 }

    function test_wrapped_label_stays_inside_its_button() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        const button = findChild(page, "osd")
        const next = findChild(page, "exportBattery")
        const label = button.contentItem.children.find(item => item.text === button.text)
        verify(!!label)
        const original = bridge.state.language
        try {
            for (const language of [1, 2]) {
                bridge.send("language", language)
                tryVerify(() => bridge.state.language === language)
                button.font.pixelSize = 20
                tryVerify(() => label.lineCount > 1)
                tryVerify(() => {
                    const bottom = label.mapToItem(page, 0, label.paintedHeight).y
                    return bottom <= button.y + button.height && bottom <= next.y
                }, 1000, "Text extends below the toggle")
            }
        } finally {
            bridge.send("language", original)
            tryVerify(() => bridge.state.language === original)
        }
    }
}
