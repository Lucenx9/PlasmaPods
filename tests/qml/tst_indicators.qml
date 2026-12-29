import QtQuick
import QtTest
import org.kde.kirigami as K
import "../../plasmoid/contents/ui" as Pods
import "../../plasmoid/contents/ui/batterytext.js" as Colors

TestCase {
    id: view
    name: "Indicators"
    when: windowShown
    visible: true
    width: 320
    height: 175
    K.Theme.inherit: false

    ToggleBridge { id: bridge }
    Rectangle { anchors.fill: parent; color: K.Theme.backgroundColor }
    component ExampleSwitch: Pods.Toggle {
        width: view.width
        api: bridge
        symbol: Qt.resolvedUrl("../../plasmoid/contents/images/ear.svg")
        text: "Auto Pause"
    }
    Column {
        ExampleSwitch { id: onSwitch; enabledValue: true }
        ExampleSwitch { id: offSwitch; enabledValue: false }
        Pods.CycleOption { id: option; api: bridge; selected: true; text: "ANC" }
        Pods.PairSlider {
            id: slider
            width: view.width
            api: bridge
            targetValue: 25
            Accessible.name: "Volume"
        }
    }

    function initTestCase() {
        // Reproduce a panel selection color that differs from Plasma buttons.
        view.K.Theme.highlightColor = Qt.colorEqual(option.background.accent, "#44475a") ? "#6e5991" : "#44475a"
    }

    function test_selected_indicators_use_button_accent() {
        const image = grabImage(view)
        const point = trackCenter(onSwitch, false)
        compare(image.pixel(point.x, point.y), option.background.accent)
        compare(option.indicator.color, option.background.accent)
    }

    // Sample the centers of the two rounded ends, even if the row or track resizes.
    function trackCenter(control, right) {
        const row = control.contentItem
        const track = row.childAt(row.width - 1, row.height / 2)
        const radius = Math.floor(track.height / 2)
        return track.mapToItem(view, right ? track.width - radius : radius, radius)
    }

    function test_same_visible_diameter() {
        const image = grabImage(view)
        function diameter(control) {
            const knob = trackCenter(control, control.enabledValue)
            const other = trackCenter(control, !control.enabledValue)
            const center = image.pixel(knob.x, knob.y)
            verify(!Qt.colorEqual(center, image.pixel(other.x, other.y)))
            let top = knob.y
            let bottom = knob.y
            while (top > 0 && Qt.colorEqual(image.pixel(knob.x, top - 1), center)) --top
            while (bottom + 1 < image.height && Qt.colorEqual(image.pixel(knob.x, bottom + 1), center)) ++bottom
            return bottom - top + 1
        }
        compare(diameter(onSwitch), diameter(offSwitch))
    }

    function cleanup() { slider.LayoutMirroring.enabled = false }

    function test_slider_fill_and_thumb_data() {
        return [{tag: "left", mirrored: false}, {tag: "right", mirrored: true}]
    }

    function test_slider_fill_and_thumb(data) {
        slider.LayoutMirroring.enabled = data.mirrored
        const image = grabImage(slider)
        const y = Math.floor(slider.height / 2)
        const x = slider.width / 8
        const accent = option.background.accent
        compare(image.pixel(data.mirrored ? slider.width - x : x, y), accent)
        verify(!Qt.colorEqual(image.pixel(slider.width / 2, y), accent))
        const thumb = image.pixel(Math.round(slider.handle.x + slider.handle.width / 2), y)
        const ink = Colors.luminance(thumb) + 0.05
        const base = Colors.luminance(view.K.Theme.backgroundColor) + 0.05
        verify(Math.max(ink, base) >= 3 * Math.min(ink, base), thumb + " on " + view.K.Theme.backgroundColor)
    }
}
