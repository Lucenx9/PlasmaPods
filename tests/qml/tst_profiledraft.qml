import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "ProfileDraft"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    function test_delete_then_recreate_without_a_rule() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo)
        panel.preferences = true
        waitForRendering(panel, 250)
        mouseClick(findChild(panel, "openProfiles"))
        const save = findChild(panel, "saveProfile")
        const remove = findChild(panel, "deleteProfile")
        const rule = findChild(panel, "appRule")
        const submit = findChild(panel, "saveRule")
        try {
            tryCompare(save, "visible", true)
            verify(!rule.visible && !submit.visible)
            mouseClick(save)
            tryCompare(rule, "enabled", true)
            verify(rule.visible && submit.visible)
            rule.text = "org.example.Unsaved"
            verify(submit.enabled)
            bridge.send("mute", 1)
            tryVerify(() => bridge.state.muted)
            compare(rule.text, "org.example.Unsaved")
            mouseClick(remove)
            tryCompare(rule, "enabled", false)
            verify(!rule.visible && !submit.visible)
            mouseClick(save)
            tryCompare(rule, "enabled", true)
            compare(rule.text, "")
            verify(!submit.enabled)
        } finally {
            bridge.send("profileDelete", 1)
            tryCompare(rule, "enabled", false)
            bridge.send("mute", 0)
            tryVerify(() => !bridge.state.muted)
            panel.preferences = false
        }
    }
}
