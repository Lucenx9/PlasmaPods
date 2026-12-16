import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 10
    property int slot: 1
    readonly property var profile: api.state.profiles?.[slot - 1]
    readonly property var saved: profile?.settings
    readonly property string bindingId: profile?.app ?? ""
    readonly property var labels: ["", "Off", "Noise Cancellation", "Transparency", "Adaptive"]
    property var submissions: []
    readonly property string requestedApp: submissions.length ? submissions[submissions.length - 1].app : bindingId
    function loadRule() {
        submissions = []
        rule.text = bindingId
    }
    function saveApp(remove = false) {
        const app = remove ? "" : rule.text.trim()
        const submission = {app: remove ? "" : rule.appId, text: rule.text}
        submissions = submissions.concat([submission])
        api.send("profileRule", slot + ":" + app, accepted => {
            if (!accepted) submissions = submissions.filter(item => item !== submission)
        })
    }
    onBindingIdChanged: {
        const index = submissions.findIndex(item => item.app === bindingId)
        if (index < 0) loadRule()
        else {
            // Wait can skip intermediate reports. Only the latest request may update the draft.
            const latest = submissions[submissions.length - 1]
            submissions = submissions.slice(index + 1)
            if (latest.app === bindingId && rule.text === latest.text) rule.text = bindingId
        }
    }
    onSavedChanged: if (!saved) loadRule()
    onSlotChanged: loadRule()
    onVisibleChanged: loadRule()

    Picker {
        Layout.fillWidth: true
        Accessible.name: root.api.translate("Listening profiles")
        model: ["Music", "Work", "Travel", "Gaming"].map(s => root.api.translate(s))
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
        text: root.saved ? root.api.translate(root.labels[root.saved.mode]) : root.api.translate("No saved settings")
        font.bold: true
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.translate("Save your current mode, adaptive level, personalized volume and conversation setting. Only confirmed values are saved.")
    }
    RowLayout {
        QQC.Button {
            objectName: "saveProfile"
            Layout.fillWidth: true
            enabled: !!root.api.state.device?.settings?.mode && !root.api.state.pending
            text: root.api.translate(root.saved ? "Replace" : "Save")
            onClicked: root.api.send("profileSave", root.slot)
        }
        QQC.Button {
            objectName: "applyProfile"
            Layout.fillWidth: true
            enabled: !!root.saved && !root.api.state.pending && (root.api.state.modes ?? []).includes(root.saved.mode)
            text: root.api.translate("Apply")
            onClicked: root.api.send("profileApply", root.slot)
        }
        QQC.ToolButton {
            objectName: "deleteProfile"
            enabled: !!root.saved
            icon.name: "edit-delete"
            Accessible.name: root.api.translate("Delete profile")
            onClicked: root.api.send("profileDelete", root.slot)
        }
    }
    K.Separator { Layout.fillWidth: true }
    QQC.Label {
        font.bold: true
        text: root.api.translate("Application rule")
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.translate("Assign one app or enter its audio ID. The profile applies when that app starts playing on these AirPods.")
    }
    SettingsButton {
        objectName: "detectApp"
        title: root.api.translate("Assign the playing app")
        icon.name: "audio-volume-high"
        enabled: !!root.saved
        onClicked: {
            root.submissions = []
            root.api.send("profileDetect", root.slot)
        }
    }
    QQC.TextField {
        id: rule
        objectName: "appRule"
        // Match the service's normalization of application IDs.
        readonly property string appId: text.trim().replace(/(\.desktop)+$/, "")
        Layout.fillWidth: true
        enabled: !!root.saved
        maximumLength: 136
        Accessible.name: root.api.translate("Application ID")
        placeholderText: "com.spotify.Client"
        onAccepted: if (saveRule.enabled) saveRule.clicked()
    }
    GridLayout {
        columns: root.width < K.Theme.defaultFont.pixelSize * 20 ? 1 : 2
        Layout.fillWidth: true
        QQC.Button {
            id: saveRule
            objectName: "saveRule"
            Layout.fillWidth: true
            text: root.api.translate("Save rule")
            enabled: !!root.saved && !!rule.appId && root.requestedApp !== rule.appId
            onClicked: root.saveApp()
        }
        QQC.Button {
            Layout.fillWidth: true
            objectName: "removeRule"
            enabled: !!root.requestedApp
            text: root.api.translate("Remove rule")
            onClicked: root.saveApp(true)
        }
    }
}
