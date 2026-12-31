import QtQuick
import QtTest
import org.kde.kirigami as K
import "../../plasmoid/contents/ui" as Pods

TestCase {
    id: view
    width: 335
    height: 300
    name: "BatteryContrast"
    visible: true
    when: windowShown
    K.Theme.inherit: false
    K.Theme.neutralTextColor: "#f67400"
    K.Theme.positiveTextColor: "#27ae60"
    K.Theme.backgroundColor: "#eff0f1"
    K.Theme.textColor: "#232629"

    Pods.Bridge { id: bridge }
    Pods.PanelButton { id: button; vertical: false; level: 7 }
    Pods.AudioOutput {
        id: output
        width: view.width
        y: 220
        api: ToggleBridge { state: ({volume: 62, default_output: true}) }
    }
    Pods.Charge {
        id: gauge
        api: bridge
        width: 120
        height: 170
        y: 42
        slot: 0
        device: ({ levels: [80], charging: [true], optimized: [true] })
    }

    function luminance(c) {
        function linear(v) {
            return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)
        }
        return linear(c.r) * 0.2126 + linear(c.g) * 0.7152 + linear(c.b) * 0.0722
    }

    Pods.Microphone {
        id: mic
        width: view.width
        api: ToggleBridge { id: micBridge }
        K.Theme.inherit: false
        K.Theme.negativeTextColor: "#da4453"
        K.Theme.backgroundColor: "#eff0f1"
        K.Theme.textColor: "#232629"
    }

    function test_hd_error_on_breeze() {
        micBridge.publish(view, {status: "ready", current: "first", device: {model: {}}, hdMic: "failed"})
        const hint = findChild(mic, "micHint")
        verify(hint.visible)
        const ratio = (luminance(mic.K.Theme.backgroundColor) + 0.05) / (luminance(hint.color) + 0.05)
        verify(ratio >= 4.5, hint.text + " contrast " + ratio)
    }

    function test_panel_indicators_on_breeze() {
        const level = findChild(button, "batteryPercentage")
        const status = findChild(gauge, "optimizedStatus")
        const bolt = findChild(gauge, "chargingBolt")
        const check = findChild(output, "outputCheck")
        const background = luminance(view.K.Theme.backgroundColor)
        for (const label of [level, status]) {
            verify(label.visible)
            const ratio = (background + 0.05) / (luminance(label.color) + 0.05)
            verify(ratio >= 4.5, label.text + " contrast " + ratio)
        }
        for (const icon of [bolt, check]) {
            verify(icon.visible)
            const contrast = (background + 0.05) / (luminance(icon.color) + 0.05)
            verify(contrast >= 3, icon.symbol + " contrast " + contrast)
        }
        compare(gauge.ink, view.K.Theme.positiveTextColor)
        view.K.Theme.backgroundColor = "#202326"
        view.K.Theme.textColor = "#fcfcfc"
        compare(level.color, view.K.Theme.neutralTextColor)
        compare(status.color, view.K.Theme.positiveTextColor)
        compare(bolt.color, view.K.Theme.positiveTextColor)
        compare(check.color, view.K.Theme.positiveTextColor)
    }
}
