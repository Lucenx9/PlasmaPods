pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: mic
    required property Bridge api
    readonly property bool sides: api.supports("microphone")
    // Older services omit the flag and decide through hdMic alone.
    // A pair is not identified until its model arrives.
    readonly property bool recording: !!api.state.device?.model && api.state.device.model.recording !== false
    readonly property string phase: api.state.hdMic ?? ""
    readonly property bool noAudio: phase === "failed" && api.state.hdMicError === "noAudio"
    readonly property bool enabledHD: api.micEnabled
    readonly property var choices: ["Automatic", "Right", "Left"].map(label => api.translate(label))
    readonly property var savedSide: api.state.microphoneSide
    readonly property int sideIndex: sideChoice.value ?? savedSide ?? 0
    readonly property string side: choices[sideIndex]
    HardwareChoice {
        id: sideChoice
        api: mic.api
        setting: "microphone"
        title: mic.api.translate("Microphone")
    }
    property bool choosing: false
    readonly property int plainMode: 1
    readonly property int stereoMode: 2
    // A reply to Forget can arrive after the user edits the open chooser.
    property var rememberChoice: null
    // Like picking an input on a Mac, enabling HD holds for later connections.
    // Forgetting the choice, or enabling HD without it, turns the default off until
    // a choice is saved again or the control session changes. Turning HD off does not.
    // Services without a revision can crash WirePlumber when HD keeps stereo, so
    // remembering stays off until chosen. Each reconnect would repeat the crash.
    property bool optedOut: false
    readonly property bool remember: rememberChoice
        ?? (rememberedHD ? !forgetting && api.revision >= forgetRevision : api.revision > 0 && !optedOut)
    onChoosingChanged: rememberChoice = null
    property bool forgetting: false
    property int forgetId: 0
    property int clearedThrough: 0
    property int acceptedForget: 0
    property double forgetRevision: 0
    readonly property var rememberedHD: api.state.rememberedHD
    onRememberedHDChanged: {
        if (!rememberedHD) clearForget()
        // A mode saved after the opt-out, here or in another widget, ends it.
        else if (!forgetting && (api.state.revision ?? 0) >= forgetRevision) optedOut = false
    }
    visible: sides || phase !== "" || !!rememberedHD
        || (recording && api.ready && api.state.hdMic === null)
    onPhaseChanged: choosing = false
    Layout.fillWidth: true
    spacing: K.Units.smallSpacing

    Connections {
        target: mic.api
        function onPickerSessionChanged() { mic.clearForget(); mic.optedOut = false; mic.choosing = false; options.close() }
    }
    onVisibleChanged: if (!visible) { choosing = false; options.close() }
    RowLayout {
        Layout.fillWidth: true
        QQC.Label {
            id: label
            objectName: "micLabel"
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: {
                if (!mic.sides || sideChoice.inFlight.length || sideChoice.pending || mic.api.settings.microphone !== undefined)
                    return sideChoice.label
                return sideChoice.title + " · " + (mic.savedSide == null ? mic.api.translate("default") : mic.api.translate("saved"))
            }
        }
        QQC.Button {
            id: picker
            objectName: "micPicker"
            PairPressGuard { api: mic.api; button: picker }
            visible: mic.sides || mic.recording
            enabled: visible
            Layout.minimumHeight: 40
            Layout.preferredWidth: Math.max(150, implicitWidth)
            // The desktop style draws its own menu arrow for this role.
            Accessible.role: Accessible.ButtonMenu
            // Qt exposes Press for this role only with a handler.
            Accessible.onPressAction: if (picker.visible && picker.enabled) picker.clicked()
            text: mic.sides ? mic.side + (mic.enabledHD ? " · HD" : "")
                : mic.api.translate(mic.enabledHD ? "High quality" : "Standard")
            Accessible.name: label.text + " · " + text
            onClicked: {
                options.returnReason = focusReason
                options.open()
            }
            QQC.Menu {
                id: options
                onAboutToShow: contentItem.enabled = true
                onAboutToHide: contentItem.enabled = false
                objectName: "micOptions"
                property int returnReason: Qt.PopupFocusReason
                width: Math.max(implicitWidth, hdOption.implicitWidth + leftPadding + rightPadding)
                x: picker.width - width
                y: picker.height
                margins: K.Units.smallSpacing
                onClosed: {
                    if (!picker.visible) return
                    picker.forceActiveFocus(returnReason)
                    // The popup may already have restored focus with a non-keyboard reason.
                    picker.focusReason = returnReason
                }
                Instantiator {
                    onObjectAdded: (index, item) => options.insertItem(index, item)
                    onObjectRemoved: (index, item) => options.removeItem(item)
                    model: mic.sides ? mic.choices : []
                    delegate: SettingsMenuItem {
                        required property int index
                        required property string modelData
                        objectName: "micSide" + index
                        text: mic.savedSide === index ? modelData + " · " + mic.api.translate("saved") : modelData
                        checkable: true
                        checked: mic.sideIndex === index
                        onTriggered: {
                            checked = Qt.binding(() => mic.sideIndex === index)
                            // A displayed fallback still needs an explicit choice to be saved.
                            // An unconfirmed side can be sent again even if it is already saved.
                            const unchanged = sideChoice.value === index && !sideChoice.canReselect &&
                                (sideChoice.inFlight.length || sideChoice.pending || mic.savedSide === index)
                            if (!unchanged) sideChoice.select(index)
                        }
                    }
                }
                QQC.MenuSeparator {
                    visible: mic.sides && mic.recording
                    height: visible ? implicitHeight : 0
                }
                SettingsMenuItem {
                    id: hdOption
                    objectName: "hdMic"
                    visible: mic.recording
                    height: visible ? implicitHeight : 0
                    text: mic.api.translate("HD microphone (Experimental)")
                    enabled: mic.phase !== ""
                    checkable: true
                    checked: mic.enabledHD
                    onTriggered: {
                        checked = Qt.binding(() => mic.enabledHD)
                        if (mic.enabledHD || mic.api.state.demo)
                            mic.api.send("hdMic", Number(!mic.enabledHD))
                        else
                            mic.choosing = !mic.choosing
                    }
                }
            }
        }
    }
    SettingToggle {
        api: mic.api
        setting: "hdMicMute"
        available: mic.api.capturing && mic.api.state.hdMicMuted !== undefined
        visible: available
        reported: mic.api.micMuted ? 1 : 0
        symbol: "microphone-sensitivity-muted"
        text: mic.api.translate("Mute microphone")
    }
    SettingToggle {
        api: mic.api
        setting: "hdMicKeepOn"
        available: mic.phase !== "" && mic.api.state.hdMicKeepOn !== undefined
        visible: available && !mic.choosing && (mic.enabledHD || mic.api.state.hdMicKeepOn === true)
        symbol: "chronometer"
        text: mic.api.translate("Keep the microphone on between recordings")
        explanation: mic.api.translate("For these AirPods, HD keeps transmitting for 60 seconds and while playback continues. Audio is discarded while no app listens. Uses more battery.")
    }
    ColumnLayout {
        visible: mic.choosing
        enabled: visible
        Layout.fillWidth: true
        QQC.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: mic.api.translate("Keep stereo? While HD is on, WirePlumber may pause automatic switching to hands-free mode for all Bluetooth headsets. Your default input may change.")
        }
        QQC.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: mic.api.translate("HD stays available between calls. Apps can start capture whenever they use this input. Turn off HD to remove it and forget your choice.")
        }
        Toggle {
            objectName: "rememberHD"
            api: mic.api
            enabledValue: mic.remember
            text: mic.api.translate("Remember this choice when these AirPods reconnect")
            symbol: "view-refresh"
            onChange: value => mic.rememberChoice = value
        }
        SettingToggle {
            id: defaultInput
            api: mic.api
            setting: "hdMicDefault"
            available: mic.phase !== "" && !mic.enabledHD && mic.api.state.hdMicDefault !== undefined
            visible: available
            symbol: "audio-input-microphone"
            text: mic.api.translate("Make HD the default input when enabled")
            explanation: mic.api.translate("Saved immediately for these AirPods. Apps using the system default may record from HD.")
        }
        SettingToggle {
            id: dictation
            api: mic.api
            setting: "hdMicDictation"
            available: mic.phase !== "" && !mic.enabledHD && mic.api.state.hdMicDictation !== undefined
            visible: available
            symbol: "audio-input-microphone"
            text: mic.api.translate("Try dictation for Superwhisper")
            explanation: mic.api.translate("Experimental. Saved immediately for these AirPods. Dictation may include audio from just before recording. Uses regular HD if unavailable.")
        }
        SettingsButton {
            objectName: "keepStereo"
            api: mic.api
            enabled: !defaultInput.sending && !dictation.sending
            title: mic.api.translate("Enable HD and keep stereo")
            target: String(mic.remember) + String(defaultInput.enabledValue) + String(dictation.enabledValue)
            onClicked: mic.start(mic.stereoMode)
        }
        SettingsButton {
            objectName: "plainHD"
            api: mic.api
            enabled: !defaultInput.sending && !dictation.sending
            title: defaultInput.enabledValue ? mic.api.translate("Enable HD with system headset switching")
                                             : mic.api.translate("Enable HD without changes")
            target: String(mic.remember) + String(defaultInput.enabledValue) + String(dictation.enabledValue)
            onClicked: mic.start(mic.plainMode)
        }
        SettingsButton {
            objectName: "cancelHD"
            api: mic.api
            title: mic.api.translate("Cancel")
            onClicked: mic.choosing = false
        }
    }
    function start(mode) {
        if (!visible || !choosing || !phase || enabledHD || defaultInput.sending) return
        const persist = remember
        choosing = false
        if (persist) {
            const previous = forgetId
            const session = api.pickerSession
            api.send("rememberHD", mode, (done, published) => {
                // Without revisions, a Forget accepted meanwhile is the newer request.
                const older = published ? published < forgetRevision : previous < acceptedForget
                if (!done || session !== api.pickerSession || older) return
                // A newer Forget still counts, but not the ones before this save.
                if (previous === forgetId) optedOut = forgetting = false
                clearedThrough = Math.max(clearedThrough, previous)
                forgetRevision = 0
            })
        } else {
            forget("sessionHD", mode)
        }
    }
    function clearForget() {
        clearedThrough = forgetId
        forgetting = false
        forgetRevision = 0
    }
    // Both Forget and a session-only start clear the saved mode. The chooser
    // can reopen before the service publishes that change.
    function forget(command, value) {
        const id = ++forgetId
        rememberChoice = null
        optedOut = true
        forgetting = true
        api.send(command, value, (done, published) => {
            if (done) acceptedForget = Math.max(acceptedForget, id)
            if (id <= clearedThrough) return
            // A rejected retry cannot undo an accepted opt-out. Older services
            // reply without a revision, so wait for rememberedHD to clear.
            if (done && (published || rememberedHD)) forgetRevision = Math.max(forgetRevision, published || Infinity)
            if (id !== forgetId) return
            forgetting = false
            // Another widget may have saved a mode while this reply was on its way.
            if (done && published && rememberedHD && api.revision > published) optedOut = false
        })
    }
    SettingsButton {
        objectName: "forgetHD"
        api: mic.api
        visible: !!mic.api.state.rememberedHD && !mic.enabledHD
        enabled: visible
        title: mic.api.translate("Forget automatic HD for these AirPods")
        onClicked: mic.forget("hdMic", 0)
    }
    QQC.Label {
        objectName: "micStatus"
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: !mic.choosing && text.length > 0
        color: mic.phase === "failed" ? K.Theme.negativeTextColor : K.Theme.textColor
        text: {
            switch (mic.phase) {
            case "": return mic.recording ? mic.api.translate("HD needs stereo (A2DP). Close apps using the Bluetooth microphone, then try again.") : ""
            case "opening": return mic.api.translate("Preparing the microphone…")
            case "unmanaged": return mic.api.translate("Select PlasmaPods HD in your app. Automatic headset switching is managed by the system.")
            case "ready": return mic.api.translate("Select PlasmaPods HD as the input in your app.")
            case "starting":
            case "active": return mic.api.captureStatus
            case "failed":
                if (mic.noAudio)
                    return mic.api.translate("HD timed out waiting for audio. Retry HD or select the standard Bluetooth microphone in your app.")
                if (mic.api.state.hdMicKeepOn === undefined && mic.api.state.hdMicDefault === undefined)
                    return mic.api.translate("HD unavailable. Check PipeWire or try HD without changes. Older services may also need FFmpeg.")
                return mic.api.state.hdMicDefault === true
                    ? mic.api.translate("HD unavailable. Check PipeWire or try HD with system headset switching.")
                    : mic.api.translate("HD unavailable. Check PipeWire or try HD without changes.")
            default: return ""
            }
        }
    }
    QQC.Label {
        objectName: "hdDefaultWarning"
        Layout.fillWidth: true
        visible: mic.enabledHD && mic.api.state.hdMicDefaultFailed === true
        wrapMode: Text.Wrap
        text: mic.api.translate("Could not confirm HD as the default input. If you want HD as the default, select it in Sound settings.")
    }
    SettingsButton {
        objectName: "retryHD"
        api: mic.api
        visible: mic.noAudio && !mic.choosing
        enabled: visible
        title: mic.api.translate("Retry HD")
        onClicked: mic.choosing = true
    }
}
