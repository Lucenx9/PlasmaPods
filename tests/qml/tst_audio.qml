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

    function test_resume_survives_disabling_pause() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true)
        const resume = findChild(audio, "resume")
        for (const choice of [true, false]) {
            bridge.send("resume", Number(choice))
            tryCompare(resume, "enabledValue", choice)
            bridge.send("pause", 0)
            tryVerify(() => !bridge.state.pause && !resume.visible && !bridge.state.resume)
            bridge.send("select", "demo-1")
            tryCompare(bridge, "current", "demo-1")
            verify(bridge.state.pause && bridge.state.resume)
            bridge.send("select", "demo-0")
            tryCompare(bridge, "current", "demo-0")
            verify(!bridge.state.resume)
            bridge.send("pause", 1)
            tryVerify(() => resume.visible)
            compare(resume.enabledValue, choice)
        }
        bridge.send("resume", 1)
        tryVerify(() => bridge.state.resume)
    }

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
}
