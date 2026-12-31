import QtQuick
import QtQuick.Controls as QQC
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "ProfileLanguage"
    when: windowShown
    width: 335
    height: 562
    visible: true

    Pods.Bridge {
        id: bridge
        property var commands: []
        function watch() {}
        property var reply
        function send(key, value, finished) {
            commands.push([key, value])
            reply = finished
        }
    }
    Pods.Profiles { id: page; api: bridge; width: parent.width }
    readonly property var picker: page.children.find(child => child instanceof QQC.ComboBox)

    function init() {
        bridge.commands = []
        bridge.reply = null
        bridge.state = {status: "ready", current: "demo-0", language: 1,
                        profiles: [{settings: {mode: 2}, app: "org.example.Music"},
                                   {settings: {mode: 3}, app: "org.example.Work"}]}
    }

    function cleanup() {
        bridge.state = {}
        page.slot = 1
        picker.currentIndex = 0
    }

    function report(app, revision = bridge.state.revision) {
        bridge.state = Object.assign({}, bridge.state, {
            revision, profiles: [{settings: {mode: 2}, app}, bridge.state.profiles[1]]
        })
    }

    function test_apply_waits_for_a_mode_reading() {
        const apply = findChild(page, "applyProfile")
        bridge.state = Object.assign({}, bridge.state, {modes: [2, 3], device: {settings: {}}})
        verify(!apply.enabled)
        bridge.state = Object.assign({}, bridge.state, {device: {settings: {mode: 3}}})
        verify(apply.enabled)
        mouseClick(apply)
        compare(bridge.commands, [["profileApply", 1]])
    }

    function test_held_profile_action_data() {
        return [
            {tag: "save becomes replace", button: "saveProfile", empty: true},
            {tag: "apply", button: "applyProfile"},
            {tag: "delete", button: "deleteProfile", mouse: true},
            {tag: "delete reassigned", button: "deleteProfile", reassign: true},
            {tag: "detect", button: "detectApp"},
            {tag: "save rule", button: "saveRule"},
            {tag: "remove rule", button: "removeRule", reassign: true},
            {tag: "unrelated update", button: "deleteProfile", unchanged: true}
        ]
    }
    function test_held_profile_action(data) {
        bridge.state = Object.assign({}, bridge.state, {
            revision: 41, modes: [2, 3], device: {settings: {mode: 2}},
            profiles: data.empty ? [{}] : bridge.state.profiles
        })
        if (data.button === "saveRule") findChild(page, "appRule").text = "org.example.Draft"
        const button = findChild(page, data.button)
        button.forceActiveFocus(Qt.TabFocusReason)
        if (data.mouse) mousePress(button)
        else keyPress(Qt.Key_Space)
        verify(button.pressed)

        // Another client can replace a profile or its rule without switching pairs.
        const profile = {settings: {mode: data.unchanged || data.reassign ? 2 : 3},
                         app: data.reassign ? "org.example.Other" : "org.example.Music"}
        const other = data.unchanged ? {} : bridge.state.profiles[1]
        bridge.state = Object.assign({}, bridge.state, {revision: 42, profiles: [profile, other]})
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        compare(bridge.commands, data.unchanged ? [["profileDelete", 1]] : [])

        if (!data.unchanged) {
            button.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
            compare(bridge.commands.length, 1)
        }
    }

    function test_held_unlink_during_rejected_assignment() {
        findChild(page, "appRule").text = "org.example.Work"
        mouseClick(findChild(page, "saveRule"))
        const unlink = findChild(page, "removeRule")
        unlink.forceActiveFocus(Qt.TabFocusReason)
        keyPress(Qt.Key_Space)
        verify(unlink.pressed)
        bridge.reply(false)
        keyRelease(Qt.Key_Space)
        compare(bridge.commands, [["profileRule", "1:org.example.Work"]])
        mouseClick(unlink)
        compare(bridge.commands[1], ["profileRule", "1:"])
    }

    function test_delete_then_recreate_data() {
        return [{tag: "accepted"}, {tag: "rejected", reject: true}, {tag: "new draft", edit: true}]
    }
    function test_delete_then_recreate(data) {
        report(null, 41)
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Unsaved"
        mouseClick(findChild(page, "deleteProfile"))
        compare(bridge.commands, [["profileDelete", 1]])
        const deleted = bridge.reply
        if (!data.reject) {
            bridge.state = Object.assign({}, bridge.state, {device: {settings: {mode: 2}}})
            mouseClick(findChild(page, "saveProfile"))
            compare(bridge.commands, [["profileDelete", 1], ["profileSave", 1]])
            report(null, 43)
        }
        if (data.edit) rule.text = "org.example.New"
        deleted(!data.reject, data.reject ? 0 : 42)
        compare(rule.text, data.edit ? "org.example.New" : data.reject ? "org.example.Unsaved" : "")
    }

    function test_edit_after_submit_data() {
        return [{tag: "confirmed", app: "org.example.Musicx"},
                {tag: "replaced", app: "org.example.Other"},
                {tag: "unlinked", app: null}]
    }

    function test_edit_after_submit(data) {
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_X)
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [["profileRule", "1:org.example.Musicx"]])
        keyClick(Qt.Key_Y)
        // An older service can skip our change if another client edits the same rule.
        report(data.app)
        compare(rule.text, "org.example.Musicxy")
        compare(findChild(page, "removeRule").enabled, !!data.app)
        keyClick(Qt.Key_Return)
        compare(bridge.commands[1], ["profileRule", "1:org.example.Musicxy"])
    }

    function test_detect_while_editing() {
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Playing"
        findChild(page, "saveRule").clicked()
        findChild(page, "detectApp").clicked()
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        report("org.example.Playing")
        compare(rule.text, "org.example.Playing")
        report("org.example.Detected")
        compare(rule.text, "org.example.Detected")
    }

    function test_detect_reply_data() {
        return [
            {tag:"unchanged", expected:"org.example.Music"},
            {tag:"rejected", reject:true, expected:"org.example.Draft"},
            {tag:"edited", edit:true, expected:"org.example.Draftx"},
            {tag:"late-report", edit:true, reportAfter:true, expected:"org.example.Draftx"},
            {tag:"early-report", edit:true, reportBefore:true, expected:"org.example.Draftx"},
            {tag:"switched", switchProfile:true, expected:"org.example.Work"}
        ]
    }

    function test_detect_reply(data) {
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Draft"
        findChild(page, "detectApp").clicked()
        compare(bridge.commands, [["profileDetect", 1]])
        if (data.switchProfile) {
            picker.forceActiveFocus()
            keyClick(Qt.Key_Down)
        } else if (data.edit) {
            rule.forceActiveFocus()
            keyClick(Qt.Key_X)
        }
        if (data.reportBefore) report("org.example.Detected")
        bridge.reply(!data.reject)
        if (data.reportAfter) report("org.example.Detected")
        compare(rule.text, data.expected)
    }

    function test_rejected_detection_keeps_pending_save() {
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Other"
        findChild(page, "saveRule").clicked()
        bridge.reply(true)
        findChild(page, "detectApp").clicked()
        bridge.reply(false)
        rule.text = "org.example.Draft"
        report("org.example.Other")
        compare(rule.text, "org.example.Draft")
    }

    function test_save_during_detection_data() {
        return [
            {tag:"reply-first", early:true},
            {tag:"report-first"},
            {tag:"coalesced", coalesced:true},
            {tag:"after-remove", early:true, prior:null},
            {tag:"after-save", early:true, prior:"org.example.Earlier"}
        ]
    }

    function test_save_during_detection(data) {
        const rule = findChild(page, "appRule")
        const save = findChild(page, "saveRule")
        if (data.prior === null) findChild(page, "removeRule").clicked()
        else if (data.prior) {
            rule.text = data.prior
            save.clicked()
        }
        findChild(page, "detectApp").clicked()
        const detected = bridge.reply
        if (data.early) detected(true)
        rule.text = "org.example.Later"
        save.clicked()
        verify(!save.enabled)
        rule.text = "org.example.Draft"
        if (data.prior !== undefined) report(data.prior)
        if (!data.coalesced) report("org.example.Detected")
        compare(rule.text, "org.example.Draft")
        report("org.example.Later")
        if (!data.early) detected(true)
        compare(rule.text, "org.example.Draft")
        verify(save.enabled)
    }

    function test_return_during_removal_data() {
        return [
            {tag:"rejected", expected:"org.example.Music"},
            {tag:"reject-both", detect:true, expected:"org.example.Music"},
            {tag:"reverse-replies", detect:true, reverse:true, expected:"org.example.Music"},
            {tag:"profile", switchProfile:true, expected:"org.example.Music"},
            {tag:"edited", draft:"org.example.Draft", expected:"org.example.Draft"},
            {tag:"retyped", accepted:true, draft:"org.example.Music", expected:"org.example.Music"},
            {tag:"removed", accepted:true, expected:""}
        ]
    }

    function test_return_during_removal(data) {
        const rule = findChild(page, "appRule")
        const remove = findChild(page, "removeRule")
        remove.clicked()
        const removed = bridge.reply
        compare(bridge.commands, [["profileRule", "1:"]])
        if (data.switchProfile) {
            picker.forceActiveFocus()
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Up)
        } else {
            page.visible = false
            page.visible = true
        }
        compare(rule.text, "")
        if (data.draft) rule.text = data.draft
        if (data.detect) findChild(page, "detectApp").clicked()
        if (data.reverse) bridge.reply(false)
        removed(!!data.accepted)
        if (data.detect && !data.reverse) bridge.reply(false)
        if (data.accepted) report(null)
        compare(remove.enabled, !data.accepted)
        compare(rule.text, data.expected)
        compare(findChild(page, "saveRule").enabled, !!data.draft)
    }

    function test_rejected_removal_after_detection() {
        const rule = findChild(page, "appRule")
        findChild(page, "detectApp").clicked()
        const detected = bridge.reply
        findChild(page, "removeRule").clicked()
        detected(true)
        report("org.example.Detected")
        bridge.reply(false)
        compare(rule.text, "org.example.Detected")
        verify(!findChild(page, "saveRule").enabled)
    }

    function test_manual_rule_waits_for_matching_revision() {
        report("org.example.Music", 41)
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Later"
        const save = findChild(page, "saveRule")
        save.clicked()
        bridge.reply(true, 43)
        report("org.example.Earlier", 42)
        compare(rule.text, "org.example.Later")
        verify(!save.enabled)
        report("org.example.Later", 43)
        compare(rule.text, "org.example.Later")
        verify(!save.enabled)
    }

    function test_external_rule_during_draft_data() {
        return [{tag: "assignment", app: "org.example.Other"}, {tag: "removal", app: null},
                {tag: "older service", app: "org.example.Other", legacy: true}]
    }

    function test_external_rule_during_draft(data) {
        if (!data.legacy) report("org.example.Music", 41)
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        // A second widget or the CLI edits the same saved profile.
        report(data.app, data.legacy ? undefined : 42)
        compare(rule.text, "org.example.Musicx")
        verify(findChild(page, "saveRule").enabled)
        compare(findChild(page, "removeRule").enabled, !!data.app)

        // A new session always loads the saved rule, even for the same pair.
        if (data.legacy) bridge.state = Object.assign({}, bridge.state, {current: "demo-1"})
        else report(data.app, 1)
        compare(rule.text, data.app ?? "")
        verify(!findChild(page, "saveRule").enabled)
        report("org.example.Next", data.legacy ? undefined : 2)
        compare(rule.text, "org.example.Next")
    }

    function test_draft_across_revision_data() {
        return [{tag:"manual"}, {tag:"detection", detect:true},
                {tag:"manual-early", early:true}, {tag:"detection-early", detect:true, early:true}]
    }

    function test_draft_across_revision(data) {
        report("org.example.Music", 41)
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Other"
        findChild(page, data.detect ? "detectApp" : "saveRule").clicked()
        rule.text = "org.example.Draft"
        if (!data.early) bridge.reply(true, 42)
        report("org.example.Other", 42)
        if (data.early) bridge.reply(true, 42)
        compare(rule.text, "org.example.Draft")
    }

    function test_rule_after_coalesced_reversal_data() {
        return [{tag:"reply-first"}, {tag:"wait-first", late:true}, {tag:"both-waits-first", late:true, both:true}]
    }

    function test_rule_after_coalesced_reversal(data) {
        report("org.example.Music", 41)
        const rule = findChild(page, "appRule")
        const save = findChild(page, "saveRule")
        rule.text = "org.example.Other"
        save.clicked()
        bridge.reply(true, 42)
        rule.text = "org.example.Music"
        save.clicked()
        if (!data.late) bridge.reply(true, 43)
        report("org.example.Music", 43)
        if (data.late && !data.both) bridge.reply(true, 43)
        compare(rule.text, "org.example.Music")
        report("org.example.Other", 44)
        if (data.both) bridge.reply(true, 43)
        compare(rule.text, "org.example.Other")
        verify(!save.enabled)
    }

    function test_reverse_before_report_data() {
        return [{tag:"accepted", accepted:true}, {tag:"rejected", accepted:false}]
    }

    function test_reverse_before_report(data) {
        const rule = findChild(page, "appRule")
        const save = findChild(page, "saveRule")
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Backspace)
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [["profileRule", "1:org.example.Musicx"],
                                  ["profileRule", "1:org.example.Music"]])
        verify(!save.enabled)
        bridge.reply(data.accepted)
        compare(save.enabled, !data.accepted)
        report("org.example.Musicx")
        compare(rule.text, "org.example.Music")
        compare(save.enabled, !data.accepted)
        if (data.accepted) {
            report("org.example.Music")
            verify(!save.enabled)
        }
    }

    function test_restore_after_remove_data() {
        return [{tag:"all", coalesced:false}, {tag:"latest", coalesced:true}]
    }

    function test_restore_after_remove(data) {
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Other"
        findChild(page, "saveRule").clicked()
        const remove = findChild(page, "removeRule")
        verify(remove.enabled)
        remove.clicked()
        rule.forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [["profileRule", "1:org.example.Other"],
                                  ["profileRule", "1:"],
                                  ["profileRule", "1:org.example.Other"]])
        if (!data.coalesced) {
            report("org.example.Other")
            report(null)
            compare(rule.text, "org.example.Other")
        }
        report("org.example.Other")
        verify(!findChild(page, "saveRule").enabled)
        remove.clicked()
        report(null)
        compare(rule.text, "")
    }

    function test_same_application_id() {
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus()
        rule.text = "org.example.Music.desktop"
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [])
        rule.text = "org.example.Other.desktop"
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [["profileRule", "1:org.example.Other.desktop"]])
    }

    function test_return_before_report_data() {
        return [{tag:"profile"}, {tag:"page", reopen:true}, {tag:"rejected", reject:true}]
    }

    function test_return_before_report(data) {
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Other"
        rule.forceActiveFocus()
        keyClick(Qt.Key_Return)
        const firstReply = bridge.reply
        if (data.reopen) {
            page.visible = false
            page.visible = true
        } else {
            picker.forceActiveFocus()
            keyClick(Qt.Key_Down)
            compare(rule.text, "org.example.Work")
            keyClick(Qt.Key_Up)
        }
        compare(rule.text, "org.example.Other")
        firstReply(!data.reject)
        const save = findChild(page, "saveRule")
        compare(save.enabled, !!data.reject)
        if (data.reject) return
        rule.text = "org.example.Music"
        rule.forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(bridge.commands[1], ["profileRule", "1:org.example.Music"])
        report("org.example.Other")
        compare(rule.text, "org.example.Music")
        report("org.example.Music")
        verify(!save.enabled)
    }

    function test_pending_rule_ends_with_session_data() {
        return [{tag:"switch"}, {tag:"reconnect", reconnect:true}, {tag:"restart"}]
    }

    function test_pending_rule_ends_with_session(data) {
        bridge.state = Object.assign({}, bridge.state, {revision: 42})
        const rule = findChild(page, "appRule")
        rule.text = "org.example.Other"
        findChild(page, "saveRule").clicked()
        const original = bridge.state
        if (data.reconnect) bridge.state = Object.assign({}, original, {status: "offline", revision: 43})
        bridge.state = Object.assign({}, original, {current: data.tag === "switch" ? "demo-1" : "demo-0",
                                                    revision: data.tag === "restart" ? 1 : 44})
        compare(rule.text, "org.example.Music")
        verify(!findChild(page, "saveRule").enabled)
        bridge.reply(false)
        compare(rule.text, "org.example.Music")
    }

    function test_report_for_another_profile() {
        const rule = findChild(page, "appRule")
        const save = findChild(page, "saveRule")
        rule.text = "org.example.Other"
        save.clicked()
        picker.forceActiveFocus()
        keyClick(Qt.Key_Down)
        rule.text = "org.example.Office"
        save.clicked()
        report("org.example.Other")
        report(null)
        compare(rule.text, "org.example.Office")
        verify(!save.enabled)
        keyClick(Qt.Key_Up)
        compare(rule.text, "")
        verify(!findChild(page, "removeRule").enabled)
        keyClick(Qt.Key_Down)
        compare(rule.text, "org.example.Office")
        bridge.reply(false)
        verify(save.enabled)
    }

    function test_return_to_original_app() {
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        keyClick(Qt.Key_Return)
        rule.text = "org.example.Music.desktop"
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Y)
        report("org.example.Musicx")
        report("org.example.Music")
        compare(rule.text, "org.example.Music.desktopy")
    }

    function test_removal_after_save() {
        const rule = findChild(page, "appRule")
        rule.forceActiveFocus()
        keyClick(Qt.Key_X)
        keyClick(Qt.Key_Return)
        keyClick(Qt.Key_Y)
        keyClick(Qt.Key_Backspace)
        report("org.example.Musicx")
        report(null)
        compare(rule.text, "")
    }

    property Transition pickerExit: Transition { PauseAnimation { duration: 100 } }

    function test_cancel_preserves_draft() {
        const rule = findChild(page, "appRule")
        const exit = picker.popup.exit
        picker.popup.exit = pickerExit
        try {
            rule.text = "org.example.Draft"
            picker.forceActiveFocus()
            keyClick(Qt.Key_Space)
            tryCompare(picker.popup, "opened", true)
            keyClick(Qt.Key_Down)
            keyClick(Qt.Key_Escape)
            verify(!picker.popup.opened && picker.popup.visible)
            keyClick(Qt.Key_Return)
            compare(rule.text, "org.example.Draft")
            compare(page.slot, 1)
            compare(picker.currentIndex, 0)
        } finally {
            picker.popup.close()
            tryCompare(picker.popup, "visible", false)
            picker.popup.exit = exit
        }
    }

    function test_profile_menu() {
        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        tryCompare(picker.popup, "opened", true)
        keyClick(Qt.Key_Down)
        keyClick(Qt.Key_Return)
        tryCompare(picker.popup, "visible", false)
        compare(page.slot, 2)
        compare(findChild(page, "appRule").text, "org.example.Work")
        keyClick(Qt.Key_Up)
        compare(page.slot, 1)
    }

    function test_translate_while_editing() {
        const rule = findChild(page, "appRule")
        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Down)
        compare(picker.currentText, "Work")
        compare(rule.text, "org.example.Work")
        rule.text = "org.example.Draft"
        bridge.state = Object.assign({}, bridge.state, {language: 2})
        compare(picker.currentText, "Lavoro")
        compare(rule.text, "org.example.Draft")
        compare(bridge.commands.length, 0)
        rule.forceActiveFocus()
        keyClick(Qt.Key_Return)
        compare(bridge.commands, [["profileRule", "2:org.example.Draft"]])

        picker.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Up)
        compare(picker.currentText, "Musica")
        compare(rule.text, "org.example.Music")
    }
}
