import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "Hardware"
    visible: true
    when: windowShown
    width: 295
    height: 640
    Pods.Bridge { id: bridge }
    Pods.Hardware { id: page; api: bridge; width: parent.width }

    function initTestCase() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true, "This test requires the demo service")
    }

    function test_cycle_requires_an_explicit_choice_of_two_modes() {
        const original = bridge.state
        const apply = findChild(page, "applyCycle")
        try {
            bridge.state = Object.assign({}, original, {
                cycle_mask: 14, savedControls:{}, device: Object.assign({}, original.device, { settings: { allowOff: 0 } })
            })
            tryVerify(() => !findChild(page, "cycle1").visible)
            verify(!apply.enabled)
            waitForRendering(page, 250)
            mouseClick(findChild(page, "cycle2"))
            verify(!apply.enabled)
            mouseClick(findChild(page, "cycle8"))
            verify(apply.enabled)
            compare(bridge.settings.cycle, 6)
            mouseClick(findChild(page, "cycle8"))
            mouseClick(findChild(page, "cycle2"))
            verify(apply.enabled, "An explicit choice can match the default")
        } finally {
            bridge.state = original
        }
        bridge.send("cycle", 6)
        tryVerify(() => bridge.settings.cycle === 6)
        waitForRendering(page, 100)
        mouseClick(findChild(page, "cycle8"))
        verify(apply.enabled)
        mouseClick(apply)
        tryVerify(() => bridge.settings.cycle === 14)
        tryCompare(apply, "enabled", false)
        bridge.send("cycle", 6)
        tryVerify(() => bridge.settings.cycle === 6)
    }

    function test_max_2_cycle_is_labelled_as_a_widget_default() {
        const original = bridge.state
        try {
            // Apple documents the earbud and Max 1 cycles, but not the Max 2 cycle.
            const cases = [["earbuds", false, true, "default"], ["Max 1", true, false, "default"],
                           ["Max 2", true, true, "widget default"]]
            for (const [name, headphones, adaptive, source] of cases) {
                const controls = original.device.model.controls.filter(key => adaptive || key !== "level")
                const model = Object.assign({}, original.device.model, {controls})
                bridge.state = Object.assign({}, original, {
                    revision: bridge.revision + 1, savedControls: {}, device: Object.assign({}, original.device, {
                        model, headphones, settings: {}, pendingEdits: {}
                    })
                })
                waitForRendering(page, 100)
                verify(findChild(page, "cycleTitle").text.endsWith(" · " + bridge.translate(source)), name)
            }
        } finally {
            bridge.state = original
        }
    }

    function test_settings_show_defaults_and_unconfirmed_values() {
        const original = bridge.state
        try {
            for (const language of [1, 2]) {
                bridge.state = Object.assign({}, original, {
                    language, savedControls:{}, device: Object.assign({}, original.device, {
                        settings: {}, pendingEdits: {
                            swipe: {value: 1, state: "sent"}, swipeInterval: {value: 3, state: "sent"}
                        }
                    })
                })
                waitForRendering(page, 100)
                const swipe = findChild(page, "swipe")
                verify(swipe.enabledValue)
                compare(swipe.text, bridge.translate("Swipe for volume"))
                compare(findChild(page, "swipeInterval").currentIndex, 2)
                for (const key of ["press", "hold", "calls"]) {
                    const field = findChild(page, key)
                    compare(field.currentIndex, 0)
                    const source = key === "calls" ? "default" : "widget default"
                    verify(field.Accessible.name.endsWith(bridge.translate(source)))
                    verify(field.mapToItem(page, field.width, 0).x <= page.width + 1)
                }
                compare(findChild(page, "chimePercent").text, "75%")
                compare(bridge.settings.cycle, 6)
                verify(findChild(page, "cycle2").checked && findChild(page, "cycle4").checked)
                verify(!findChild(page, "applyCycle").enabled)
                compare(bridge.settings.crown, undefined)
                compare(bridge.state.device.settings.press, undefined)
                verify(!findChild(page, "crown").visible)
            }
        } finally {
            bridge.state = original
        }
        findChild(page, "swipeInterval").activated(1)
        tryVerify(() => bridge.settings.swipeInterval === 2)
        findChild(page, "calls").activated(1)
        tryVerify(() => bridge.settings.calls === 1)
        findChild(page, "swipeInterval").activated(0)
        tryVerify(() => bridge.settings.swipeInterval === 1)
        findChild(page, "calls").activated(0)
        tryVerify(() => bridge.settings.calls === 0)
    }

    function test_picker_reply_revision() {
        let revision = 0
        bridge.send("press", bridge.settings.press, (accepted, published) => {
            if (accepted) revision = published
        })
        tryVerify(() => revision > 0 && bridge.state.revision >= revision)
    }

    function test_tone_volume_uses_one_commit_per_drag_and_supports_the_keyboard() {
        bridge.send("chime", 50)
        tryVerify(() => bridge.settings.chime === 50)
        const slider = findChild(page, "chime")
        const percent = findChild(page, "chimePercent")
        tryCompare(percent, "text", "50%")
        waitForRendering(page, 100)
        const y = slider.height / 2
        mousePress(slider, slider.width / 2, y)
        mouseMove(slider, slider.width * 0.65, y)
        mouseMove(slider, slider.width * 0.85, y)
        verify(slider.value > 60)
        compare(bridge.settings.chime, 50)
        mouseRelease(slider, slider.width * 0.85, y)
        tryVerify(() => bridge.settings.chime > 60)
        const level = bridge.settings.chime
        slider.forceActiveFocus()
        keyClick(Qt.Key_Left)
        tryVerify(() => bridge.settings.chime === level - 1)
        compare(percent.text, (level - 1) + "%")
        bridge.send("chime", 75)
        tryVerify(() => bridge.settings.chime === 75)
    }

    function test_tone_title_wraps_at_large_text() {
        const original = bridge.state
        try {
            bridge.state = Object.assign({}, original, {
                revision: original.revision + 1, language: 2, savedControls: {},
                device: Object.assign({}, original.device, {settings: {}, pendingEdits: {}})
            })
            waitForRendering(page, 100)
            const title = findChild(page, "toneTitle")
            const originalSize = title.font.pixelSize
            try {
                title.font.pixelSize = 20
                waitForRendering(page, 100)
                verify(title.paintedWidth <= title.width + 1,
                       "tone title overflows percent: " + title.paintedWidth + " > " + title.width)
            } finally {
                title.font.pixelSize = originalSize
            }
        } finally {
            bridge.state = original
        }
    }
}
