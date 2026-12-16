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

    function loadRule() {
        rule.text = activeRule?.requestedApp ?? ""
    }
    function saveApp(remove = false) {
        const app = remove ? "" : rule.text.trim()
        const target = activeRule
        const submission = {app: remove ? "" : rule.appId, text: rule.text}
        target.submissions = target.submissions.concat([submission])
        api.send("profileRule", slot + ":" + app, accepted => {
            if (!accepted && target) target.submissions = target.submissions.filter(item => item !== submission)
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
            readonly property var profile: root.api.state.profiles?.[index]
            readonly property string bindingId: profile?.app ?? ""
            readonly property string pair: root.api.ready && profile?.settings ? root.api.current : ""
            readonly property bool selected: root.slot === index + 1
            property var submissions: []
            readonly property var latest: submissions[submissions.length - 1]
            readonly property string requestedApp: latest?.app ?? bindingId
            onPairChanged: {
                submissions = []
                if (selected) rule.text = bindingId
            }
            onBindingIdChanged: {
                const match = submissions.findIndex(item => item.app === bindingId)
                // An intermediate report must leave a newer draft intact.
                if (selected && (match < 0 || (latest.app === bindingId && rule.text === latest.text)))
                    rule.text = bindingId
                submissions = match < 0 ? [] : submissions.slice(match + 1)
            }
        }
    }

    Picker {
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
            root.activeRule.submissions = []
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
            enabled: !!root.saved && !!rule.appId && root.activeRule?.requestedApp !== rule.appId
            onClicked: root.saveApp()
        }
        QQC.Button {
            Layout.fillWidth: true
            objectName: "removeRule"
            enabled: !!root.activeRule?.requestedApp
            text: root.api.translate("Remove rule")
            onClicked: root.saveApp(true)
        }
    }
}
