import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 5
    readonly property bool canEditPause: api.autoPause.value && !api.autoPause.sending
    readonly property int duckMode: api.state.duckMode ?? 0
    SettingsButton {
        objectName: "output"
        api: view.api
        readonly property var choice: api.outputChoice
        session: choice.session
        title: api.translate(!choice.available ? "Output unavailable" : choice.isDefault ? "Default audio output"
            : choice.pending ? "Switching output…" : "Use as default audio output")
        icon.source: choice.isDefault ? "../images/check.svg" : "../images/headphones.svg"
        enabled: choice.canSelect && !choice.pending
        onClicked: {
            if (visualFocus) nextItemInFocusChain().forceActiveFocus(Qt.TabFocusReason)
            choice.select(1)
        }
    }
    HardwareToggle {
        api: view.api
        setting: "one"
        title: api.translate("Noise Cancellation with One AirPod")
        explanation: !unconfirmed ? api.translate("To use it, select ANC under Noise Control.") :
            api.state.canRefreshOne ? api.translate("Refresh the controls to check this setting.") :
            api.oneRefreshUnavailable
        symbol: Qt.resolvedUrl("../images/headphones.svg")
    }
    RefreshButton { api: view.api }
    HardwareToggle {
        api: view.api
        setting: "allowOff"
        title: api.translate("Allow Off Mode")
        explanation: api.offModeWarning
        symbol: Qt.resolvedUrl("../images/off.svg")
    }
    HardwareToggle {
        api: view.api
        setting: "personal"
        title: api.translate("Personalized Volume")
        symbol: Qt.resolvedUrl("../images/volume.svg")
    }
    Microphone { id: microphone; objectName: "microphone"; api: view.api }
    K.Separator { Layout.fillWidth: true; visible: microphone.visible }
    SettingToggle {
        api: view.api
        setting: "pauseLast"
        visible: !view.api.headphones && !!view.api.state.pause
        enabled: visible && view.canEditPause
        symbol: Qt.resolvedUrl("../images/pause.svg")
        text: view.api.translate("Pause only when the last AirPod is removed")
    }
    SettingToggle {
        api: view.api
        setting: "resume"
        visible: view.api.state.pause ?? false
        enabled: visible && view.canEditPause
        symbol: Qt.resolvedUrl("../images/play.svg")
        text: view.api.translate("Resume when worn again")
    }
    SettingToggle {
        api: view.api
        setting: "stem"
        visible: view.api.supports("stem")
        enabled: visible
        symbol: Qt.resolvedUrl("../images/next.svg")
        text: view.api.translate("Double press for next, triple for previous")
        reported: view.api.state.device?.stem ? 1 : 0
    }
    K.Separator {
        Layout.fillWidth: true
        visible: speechMode.visible && (view.api.state.pause || view.api.supports("stem"))
    }
    GridLayout {
        columns: view.width < K.Theme.defaultFont.pixelSize * 20 ? 1 : 2
        Layout.fillWidth: true
        visible: view.api.supports("conversation")
        enabled: visible
        QQC.Label {
            id: modeTitle
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: view.api.translate("During conversations")
        }
        SettingPicker {
            id: speechMode
            Layout.fillWidth: parent.columns === 1
            Layout.preferredWidth: Math.max(150, implicitWidth)
            objectName: "duckMode"
            Accessible.name: modeTitle.text
            Accessible.description: displayText + (conversationHint.visible ? ". " + conversationHint.text : "")
            implicitContentWidthPolicy: QQC.ComboBox.WidestText
            model: ["Volume cap", "Relative volume", "Pause playback"].map(label => view.api.translate(label))
            request: SettingRequest {
                api: view.api
                setting: "duckMode"
                reported: view.duckMode
            }
            // Leaving Pause resets resume in the same command, before any later edits.
            onActivated: i => submit(i, i, i === 2 ? null : speechResume)
        }
    }
    SettingToggle {
        id: speechResume
        api: view.api
        setting: "duckResume"
        available: view.duckMode === 2 || speechMode.submittedIndex === 2
        visible: view.api.supports("conversation") && view.duckMode === 2
        enabled: visible && speechMode.currentIndex === 2 && !speechMode.sending
        symbol: Qt.resolvedUrl("../images/play.svg")
        text: view.api.translate("Resume if speech ends within 30 s")
    }
    GridLayout {
        columns: view.width < K.Theme.defaultFont.pixelSize * 20 ? 1 : 2
        Layout.fillWidth: true
        visible: view.api.supports("conversation") && view.duckMode !== 2
        enabled: visible && speechMode.currentIndex === view.duckMode && !speechMode.sending
        QQC.Label {
            id: limitTitle
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: view.api.translate(view.duckMode === 1 ? "Share of original volume" : "Maximum volume")
        }
        SettingPicker {
            id: limitPicker
            // The same percentage means a cap or a share of the original volume.
            inputSession: [view.api.pickerSession, view.duckMode]
            Layout.fillWidth: parent.columns === 1
            Layout.preferredWidth: Math.max(150, implicitWidth)
            objectName: "duck"
            Accessible.name: modeTitle.text + " · " + limitTitle.text
            readonly property var limits: [0,15,25,40,60]
            model: [view.api.translate("Unchanged"),"15%","25%","40%","60%"]
            request: SettingRequest {
                api: view.api
                setting: "duck"
                reported: limitPicker.limits.indexOf(view.api.state.duck ?? 0)
            }
            implicitContentWidthPolicy: QQC.ComboBox.WidestText
            displayText: currentIndex < 0 ? view.api.state.duck + "%" : currentText
            onActivated: i => submit(limits[i], i)
        }
    }
    QQC.Label {
        id: conversationHint
        objectName: "conversationHint"
        visible: speechMode.visible && !view.api.conversation.value
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Turn on Conversation Awareness in the main panel.")
    }
    K.Separator { Layout.fillWidth: true; visible: speechMode.visible && restore.visible }
    SettingToggle {
        id: restore
        api: view.api
        setting: "restore"
        visible: view.api.supports("mode")
        enabled: visible && (!!view.api.state.restore || view.api.modeConfirmed)
        symbol: Qt.resolvedUrl("../images/restore.svg")
        text: view.api.translate("Pin listening settings")
        Accessible.description: restoreHint.text
    }
    QQC.Label {
        id: restoreHint
        visible: restore.visible
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Each reconnect restores the values confirmed when you turned this on. Later changes are temporary until you turn it off.")
    }
}
