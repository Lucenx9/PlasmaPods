import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "Audio"
    when: windowShown
    visible: true
    width: 360
    height: 800
    Pods.Bridge { id: bridge }
    Pods.Playback { id: audio; api: bridge; width: parent.width }

    function test_removal_and_speech_choices() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true)
        const last = findChild(audio, "pauseLast")
        const mode = findChild(audio, "duckMode")
        const resume = findChild(audio, "duckResume")
        const level = findChild(audio, "duck")
        verify(!!last && !!mode && !!resume)
        tryVerify(() => last.visible && last.width > 0)
        waitForRendering(last, 250)
        mouseClick(last)
        tryVerify(() => bridge.state.pauseLast)
        mouseClick(last)
        tryVerify(() => !bridge.state.pauseLast)

        compare(mode.currentIndex, 0)
        verify(level.visible && !resume.visible)
        mode.activated(1)
        tryCompare(mode, "currentIndex", 1)
        compare(mode.currentText, bridge.italian ? "Volume relativo" : "Relative volume")
        mode.activated(2)
        tryVerify(() => resume.visible && !level.visible)
        waitForRendering(resume, 250)
        mouseClick(resume)
        tryVerify(() => bridge.state.duckResume)
        mode.activated(0)
        tryVerify(() => !bridge.state.duckResume && level.visible && !resume.visible)
        verify(mode.x + mode.width <= audio.width)
    }

    function test_conversation_pickers_keep_selection_across_language_changes() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true)
        const mode = findChild(audio, "duckMode")
        const level = findChild(audio, "duck")
        const originalLang = bridge.state.language
        const originalMode = bridge.state.duckMode
        const originalDuck = bridge.state.duck
        try {
            bridge.send("language", 1)
            tryVerify(() => bridge.state.language === 1)
            mode.forceActiveFocus()
            keyClick(Qt.Key_Down)
            tryVerify(() => bridge.state.duckMode === 1)
            level.forceActiveFocus()
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Down)
            tryVerify(() => bridge.state.duck === 25)
            compare(mode.currentIndex, 1)
            compare(level.currentIndex, 2)
            bridge.send("language", 2)
            tryVerify(() => bridge.state.language === 2)
            compare(mode.currentIndex, 1, "duckMode reset when language changed")
            compare(level.currentIndex, 2, "duck reset when language changed")
        } finally {
            bridge.send("duckMode", originalMode)
            bridge.send("duck", originalDuck)
            bridge.send("language", originalLang)
            tryVerify(() => bridge.state.language === originalLang &&
                bridge.state.duckMode === originalMode && bridge.state.duck === originalDuck)
        }
    }
}
