pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 10
    property int slot: 1
    readonly property var labels: ["", "Off", "Noise Cancellation", "Transparency", "Adaptive"]
    readonly property var profileNames: ["Music", "Work", "Travel", "Gaming"]
    readonly property var activeRule: rules.count ? rules.objectAt(slot - 1) : null
    readonly property var saved: activeRule?.profile?.settings
    // Wait rebuilds every profile. Cancel a held press only if its slot or contents change.
    readonly property string profileTarget: JSON.stringify([slot, activeRule?.profile])

    function loadRule(app = activeRule?.requestedApp ?? "") {
        rule.text = app
        rule.submission = activeRule?.latest
    }
    function saveApp(remove = false) {
        const app = remove ? "" : rule.text.trim()
        submitRule("profileRule", slot + ":" + app, {app: remove ? "" : rule.appId})
    }
    function submitRule(key, value, submission) {
        const target = activeRule
        const showingRule = rule.text === target.requestedApp || rule.text === target.bindingId
        rule.submission = submission
        target.submissions = target.submissions.concat([submission])
        api.send(key, value, (accepted, published) => {
            if (!target?.submissions.includes(submission)) return
            if (accepted && published) {
                submission.revision = published
                target.settle()
                return
            }
            if (!accepted) {
                target.submissions = target.submissions.filter(item => item !== submission)
                target.settle()
                if (submission.app || (!showingRule && rule.text)) return
            } else {
                if (!submission.detect || target.latest !== submission) return
                // Repeat detection of the same app may never change bindingId.
                // Keep one detection and any manual changes still waiting for a report.
                target.submissions = target.submissions.filter(item => !item.detect || item === submission)
            }
            if (rule.submission === submission) loadRule()
        })
    }
    onActiveRuleChanged: loadRule()
    onVisibleChanged: loadRule()

    // Wait can deliver a rule change while a different profile is selected.
    Instantiator {
        id: rules
        model: root.profileNames.length
        delegate: QtObject {
            required property int index
            readonly property var snapshot: root.api.state
            readonly property var profile: snapshot.profiles?.[index]
            property string bindingId: ""
            // Read the app and revision together. Wait can skip a change back to the same ID.
            onSnapshotChanged: {
                updateBinding(snapshot.profiles?.[index]?.app ?? "")
                settle()
            }
            readonly property int session: profile?.settings ? root.api.pickerSession : -1
            readonly property bool selected: root.slot === index + 1
            property var submissions: []
            readonly property var latest: submissions[submissions.length - 1]
            readonly property string requestedApp: latest?.app ?? bindingId
            function settle() {
                if (!latest?.revision || latest.revision > (snapshot.revision ?? 0)) return
                const refresh = selected && rule.submission === latest
                submissions = []
                if (refresh) root.loadRule(bindingId)
            }
            onSessionChanged: {
                submissions = []
                if (selected) root.loadRule(bindingId)
            }
            function updateBinding(app) {
                if (app === bindingId) return
                // An external rule can change while the user is typing a different ID.
                const drafting = selected && !latest && rule.text !== bindingId
                bindingId = app
                if (drafting || (snapshot.revision && latest)) return
                const manual = submissions.findIndex(item => item.app === bindingId)
                const match = manual >= 0 || !bindingId ? manual : submissions.findIndex(item => item.detect)
                // Detect supersedes an earlier manual save. Its own report may follow a new edit.
                const currentEdit = rule.submission === latest
                const refresh = !latest || (latest.detect && manual >= 0)
                    || (currentEdit && (match < 0 || latest.detect || latest.app === bindingId))
                submissions = match < 0 ? [] : submissions.slice(match + 1)
                if (selected && refresh) root.loadRule(bindingId)
            }
        }
    }

    Picker {
        inputSession: root.api.pickerSession
        Layout.fillWidth: true
        Accessible.name: root.api.translate("Listening profiles")
        model: root.profileNames.map(s => root.api.translate(s))
        // Translating the model resets currentIndex. Only user input should change profiles.
        onActivated: index => {
            if (closing) currentIndex = root.slot - 1
            else root.slot = index + 1
        }
        onModelChanged: currentIndex = root.slot - 1
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.saved ? root.api.translate("Saved mode · %1").arg(root.api.translate(root.labels[root.saved.mode]))
                         : root.api.translate("No saved settings")
        font.bold: true
    }
    RowLayout {
        CommandButton {
            objectName: "applyProfile"
            api: root.api
            target: root.profileTarget
            Layout.fillWidth: true
            enabled: !!root.saved && !!root.api.state.device?.settings?.mode && !root.api.modePending
                && (root.api.state.modes ?? []).includes(root.saved.mode)
            text: root.api.translate("Apply profile")
            onClicked: root.api.send("profileApply", root.slot)
        }
        IconButton {
            id: deleteProfile
            objectName: "deleteProfile"
            enabled: !!root.saved
            icon.name: "edit-delete"
            icon.color: enabled ? K.Theme.negativeTextColor : ink
            Accessible.name: root.api.translate("Delete profile")
            QQC.ToolTip.text: Accessible.name
            QQC.ToolTip.delay: K.Units.toolTipDelay
            QQC.ToolTip.visible: visible && enabled && (hovered || visualFocus) && QQC.ToolTip.text.length > 0
            PairPressGuard { api: root.api; button: deleteProfile; target: root.profileTarget }
            onClicked: root.submitRule("profileDelete", root.slot, {app: ""})
        }
    }
    QQC.Label {
        id: saveHint
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: root.api.translate("Saves only confirmed values for mode, adaptive level, Personalized Volume and Conversation Awareness.")
    }
    SettingsButton {
        objectName: "saveProfile"
        api: root.api
        target: root.profileTarget
        enabled: root.api.modeConfirmed
        title: root.api.translate(root.saved ? "Replace with current settings" : "Save current settings")
        Accessible.description: saveHint.text
        onClicked: root.api.send("profileSave", root.slot)
    }
    K.Separator { Layout.fillWidth: true }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        font.bold: true
        text: root.api.translate("Automatic activation")
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: root.api.translate(root.saved ? "The profile applies when the linked app plays audio on these AirPods."
                                            : "Save the profile to link an app.")
    }
    SettingsButton {
        objectName: "detectApp"
        api: root.api
        target: root.profileTarget
        title: root.api.translate("Link the playing app")
        icon.source: "../images/volume.svg"
        visible: !!root.saved
        enabled: visible
        onClicked: root.submitRule("profileDetect", root.slot, {detect: true})
    }
    QQC.TextField {
        id: rule
        objectName: "appRule"
        // Retyping the original ID after reopening the page is a new draft.
        property var submission
        onTextChanged: submission = null
        // Match the service's normalization of application IDs.
        readonly property string appId: text.trim().replace(/(\.desktop)+$/, "")
        Layout.fillWidth: true
        visible: !!root.saved
        enabled: visible
        Accessible.name: root.api.translate("Application ID")
        placeholderText: root.api.translate("App ID (e.g. org.kde.elisa)")
        onAccepted: if (saveRule.enabled) saveRule.clicked()
    }
    GridLayout {
        visible: !!root.saved
        enabled: visible
        columns: root.width < K.Theme.defaultFont.pixelSize * 20 ? 1 : 2
        Layout.fillWidth: true
        CommandButton {
            id: saveRule
            objectName: "saveRule"
            api: root.api
            target: root.profileTarget
            Layout.fillWidth: true
            text: root.api.translate("Link app")
            enabled: !!rule.appId && root.activeRule?.requestedApp !== rule.appId
            onClicked: root.saveApp()
        }
        CommandButton {
            Layout.fillWidth: true
            objectName: "removeRule"
            api: root.api
            target: root.profileTarget + ":" + root.activeRule?.requestedApp
            enabled: !!root.activeRule?.requestedApp
            text: root.api.translate("Unlink app")
            onClicked: root.saveApp(true)
        }
    }
}
