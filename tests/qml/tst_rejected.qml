import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: test
    name: "RejectedSettings"
    when: windowShown
    visible: true
    width: 380
    height: 750
    property int commands: 0

    Pods.Bridge {
        id: bridge
        state: ({
            status: "ready", current: "demo-0", language: 1, duckMode: 0, duck: 0,
            modes: [2,3,4], device: {
                model: { controls: ["level", "conversation", "chime", "press"] },
                settings: {level: 50, mode: 4, chime: 50, press: 0}
            }
        })
        function watch() {}
        function call(method, args, callback) {
            test.commands++
            callback({isError: true, error: {message: "Command failed"}})
        }
    }

    Pods.LanguagePicker { id: language; api: bridge; width: test.width }
    Pods.Playback { id: playback; api: bridge; width: test.width }
    Pods.Hardware { id: hardware; api: bridge; width: test.width }
    Pods.Listening { id: listening; api: bridge; width: test.width }

    function showPage(page) {
        for (const item of [language, playback, hardware, listening]) item.visible = item === page
        waitForRendering(page, 100)
        commands = 0
    }

    function test_adaptive_feedback() {
        showPage(listening)
        const original = bridge.state
        const hasMessage = () => listening.children.some(item =>
            item.visible && item.text === bridge.translate("Adaptive level sent"))
        try {
            for (const mode of [4, 2, 3]) {
                bridge.state = Object.assign({}, original, {
                    device: Object.assign({}, original.device, {sent: {level: 55, mode}})
                })
                compare(hasMessage(), mode === 4)
            }
        } finally {
            bridge.state = original
        }
    }

    function test_picker_data() {
        return [
            {tag: "languagePicker", page: language},
            {tag: "duckMode", page: playback},
            {tag: "duck", page: playback},
            {tag: "press", page: hardware}
        ]
    }
    function test_picker(data) {
        showPage(data.page)
        const field = findChild(data.page, data.tag)
        const original = field.currentIndex
        field.forceActiveFocus()
        keyClick(Qt.Key_Down)
        compare(commands, 1)
        compare(field.currentIndex, original)
    }

    function test_drag_data() {
        return [{tag: "chime", page: hardware}, {tag: "noiseAllowed", page: listening}]
    }
    function test_drag(data) {
        showPage(data.page)
        const slider = findChild(data.page, data.tag)
        verify(slider.visible)
        mouseClick(slider, slider.width * 0.8, slider.height / 2)
        compare(commands, 1)
        compare(slider.value, 50)
    }

    function test_unchanged_data() { return test_drag_data() }
    function test_unchanged(data) {
        showPage(data.page)
        const slider = findChild(data.page, data.tag)
        mouseClick(slider, slider.width / 2 + (data.tag === "chime" ? 1 : 0), slider.height / 2)
        compare(commands, 0)
    }
}
