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
    // Beta 4 and earlier only accept hdMic. Beta 5 publishes rememberedHD even when null.
    readonly property bool singleCall: api.revision === 0 && rememberedHD === undefined
    // Keep an existing opt-out. Services without revisions lack the
    // WirePlumber version check, so leave switching to the system there.
    readonly property bool keepStereo: api.revision > 0 && rememberedHD !== "plain"
    // A reply to Forget can arrive after the user edits the open chooser.
    property var rememberChoice: null
    // Like picking an input on a Mac, enabling HD holds for later connections.
    // Forgetting the choice, or enabling HD without it, turns the default off until
    // a choice is saved again or the control session changes. Turning HD off does not.
    // Keep remembering opt-in on older services.
    property bool optedOut: false
    readonly property bool remember: rememberChoice
        ?? (rememberedHD ? !forgetting && api.revision >= forgetRevision : api.revision > 0 && !optedOut)
    // Older services cannot distinguish a saved opt-out from a new pair.
    readonly property bool offerStandby: keepStereo && !rememberedHD
        && api.state.hdMicOfferStandby === true && api.state.hdMicKeepOn === false
    property bool standbyChoice: true
    property bool advanced: false
    onChoosingChanged: {
        rememberChoice = null
        // Reopening before Wait catches up must keep the submitted choice.
        standbyChoice = keepOn.pending ? keepOn.enabledValue : true
        advanced = false
    }
    property bool forgetting: false
    property int forgetId: 0
    property int clearedThrough: 0
    property int acceptedForget: 0
    property double forgetRevision: 0
    property int pendingSaves: 0
    property double saveRevision: 0
    property double observedSave: 0
    readonly property var rememberedHD: api.state.rememberedHD
    onRememberedHDChanged: settleRemembered()
    function settleRemembered() {
        // Even a clear can come from another widget before our Forget.
        // Wait for the reply and ignore snapshots older than our choice.
        const revision = api.state.revision
        if (optedOut && revision) {
            // A later stop can hide this save before Forget replies.
            if (rememberedHD && (forgetting || forgetRevision === Infinity)) observedSave = revision
            if (forgetting || pendingSaves || revision <= saveRevision) return
            if (forgetRevision !== Infinity && revision < forgetRevision) return
        }
        if (!rememberedHD) clearForget(optedOut ? revision : 0)
        // A mode saved after the opt-out, here or in another widget, ends it.
        else if (!forgetting && (api.state.revision ?? 0) >= forgetRevision) endOptOut()
    }
    visible: sides || phase !== "" || !!rememberedHD
        || (recording && api.ready && api.state.hdMic === null)
    onPhaseChanged: choosing = false
    Layout.fillWidth: true
    spacing: K.Units.smallSpacing

    Connections {
        target: mic.api
        function onPickerSessionChanged() {
            mic.clearForget()
            mic.pendingSaves = mic.saveRevision = mic.observedSave = 0
            mic.optedOut = mic.choosing = false
            options.close()
        }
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
                    PairPressGuard { api: mic.api; button: hdOption; target: String(mic.enabledHD) }
                    objectName: "hdMic"
                    visible: mic.recording
                    height: visible ? implicitHeight : 0
                    text: mic.api.translate("HD microphone (Experimental)")
                    enabled: mic.phase !== ""
                    checkable: true
                    checked: mic.enabledHD
                    onTriggered: {
                        checked = Qt.binding(() => mic.enabledHD)
                        // Older demos accept only the single-call command.
                        if (mic.enabledHD || (mic.api.state.demo && mic.api.state.hdMicOfferStandby === undefined))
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
        id: keepOn
        api: mic.api
        setting: "hdMicKeepOn"
        available: mic.phase !== "" && mic.api.state.hdMicKeepOn !== undefined
        visible: available && (mic.enabledHD || mic.api.state.hdMicKeepOn === true)
        symbol: "chronometer"
        text: mic.api.translate("Keep the microphone on between recordings")
        explanation: standby.explanation
    }
    component SetupButton: SettingsButton {
        api: mic.api
        Accessible.role: Accessible.Button
        Accessible.onPressAction: if (visible && enabled) clicked()
    }
    ColumnLayout {
        visible: mic.choosing
        enabled: visible
        Layout.fillWidth: true
        QQC.Label {
            id: switching
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: mic.keepStereo
                ? mic.api.translate("To keep stereo while HD is on, PlasmaPods may pause automatic hands-free switching for all Bluetooth headsets. Your default input may change.")
                : mic.api.translate("The system manages automatic switching to hands-free mode.")
        }
        QQC.Label {
            id: availability
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: mic.singleCall
                ? mic.api.translate("Apps can record from HD for one call. Enable it again for the next call.")
                : mic.api.translate("HD stays available between calls. Apps can start capture whenever they use this input. Turn off HD to remove it and forget your choice.")
        }
        Toggle {
            objectName: "rememberHD"
            api: mic.api
            visible: !mic.singleCall
            enabled: visible && !keepOn.pending
            enabledValue: mic.remember
            text: mic.api.translate("Remember this choice when these AirPods reconnect")
            symbol: "view-refresh"
            onChange: value => mic.rememberChoice = value
        }
        Toggle {
            id: standby
            objectName: "standbyHD"
            api: mic.api
            visible: mic.offerStandby
            enabled: visible && !keepOn.pending
            enabledValue: mic.standbyChoice
            symbol: keepOn.symbol
            text: keepOn.text
            explanation: mic.api.translate("For these AirPods, HD keeps transmitting for 60 seconds and while playback continues. Audio is discarded while no app listens. Uses more battery.")
            onChange: value => mic.standbyChoice = value
        }
        SetupButton {
            objectName: "advancedHD"
            visible: defaultInput.available || dictation.available
            flat: true
            icon.name: mic.advanced ? "arrow-up" : "arrow-down"
            title: mic.advanced ? mic.api.translate("Hide advanced options") : mic.api.translate("Advanced options")
            onClicked: mic.advanced = !mic.advanced
        }
        SettingToggle {
            id: defaultInput
            api: mic.api
            setting: "hdMicDefault"
            available: mic.phase !== "" && !mic.enabledHD && mic.api.state.hdMicDefault !== undefined
            visible: available && mic.advanced
            symbol: "audio-input-microphone"
            text: mic.api.translate("Make HD the default input when enabled")
            explanation: mic.api.translate("Saved immediately for these AirPods. Apps using the system default may record from HD.")
        }
        SettingToggle {
            id: dictation
            api: mic.api
            setting: "hdMicDictation"
            available: mic.phase !== "" && !mic.enabledHD && mic.api.state.hdMicDictation !== undefined
            visible: available && mic.advanced
            symbol: "audio-input-microphone"
            text: mic.api.translate("Try dictation for Superwhisper")
            explanation: mic.api.translate("Experimental. Saved immediately for these AirPods. Dictation may include audio from just before recording. Uses regular HD if unavailable.")
        }
        SetupButton {
            id: enableHD
            objectName: "enableHD"
            highlighted: true
            enabled: !keepOn.pending && !defaultInput.sending && !dictation.sending
            title: mic.api.translate("Enable HD microphone")
            Accessible.description: switching.text + " " + availability.text
                + (keepOn.enabledValue || (mic.offerStandby && mic.standbyChoice) ? " " + standby.explanation : "")
            target: String(mic.singleCall) + String(mic.keepStereo) + String(mic.remember) + String(defaultInput.enabledValue) + String(dictation.enabledValue)
                + String(mic.offerStandby) + String(mic.standbyChoice) + String(keepOn.enabledValue)
            onClicked: mic.start()
        }
        SetupButton {
            objectName: "cancelHD"
            title: mic.api.translate("Cancel")
            onClicked: mic.choosing = false
        }
    }
    function start() {
        if (!visible || !choosing || !phase || enabledHD || !enableHD.enabled) return
        const stereoWithStandby = 4, stereoWithoutStandby = 3
        const mode = offerStandby ? (standbyChoice ? stereoWithStandby : stereoWithoutStandby) : (keepStereo ? 2 : 1)
        const finishStandby = offerStandby ? keepOn.track(standbyChoice) : null
        const persist = remember
        choosing = false
        if (singleCall) {
            api.send("hdMic", 1)
        } else if (persist) {
            const previous = forgetId
            const session = api.pickerSession
            pendingSaves++
            api.send("rememberHD", mode, (done, published) => {
                if (finishStandby) finishStandby(done, published)
                if (session !== api.pickerSession) return
                // Compare with the opt-out before settling a later stop from Wait.
                const older = published && forgetRevision !== Infinity
                    ? published < forgetRevision : previous < acceptedForget
                pendingSaves--
                saveRevision = Math.max(saveRevision, published || 0)
                if (optedOut && api.revision) settleRemembered()
                if (!done || older) return
                // A newer Forget still counts, but not the ones before this save.
                if (previous === forgetId) optedOut = forgetting = false
                clearedThrough = Math.max(clearedThrough, previous)
                forgetRevision = 0
            })
        } else {
            forget("sessionHD", mode, finishStandby)
        }
    }
    function endOptOut() {
        optedOut = false
        forgetRevision = 0
    }
    function clearForget(revision = 0) {
        clearedThrough = forgetId
        forgetting = false
        // A rejected retry can still race a save after this clear.
        forgetRevision = revision
    }
    // Both Forget and a session-only start clear the saved mode. The chooser
    // can reopen before the service publishes that change.
    function forget(command, value, finishStandby) {
        const id = ++forgetId
        observedSave = 0
        rememberChoice = null
        optedOut = true
        forgetting = true
        api.send(command, value, (done, published, error) => {
            if (finishStandby) finishStandby(done, published)
            // A failed settings write still clears HD for this connection.
            const unsaved = error === "Could not save settings"
            const applied = done || unsaved
            if (applied) acceptedForget = Math.max(acceptedForget, id)
            if (id <= clearedThrough) return
            // Compare revisions when both are known. A failed save or an older
            // service has no revision, so only a later request can supersede it.
            if (applied && (published || rememberedHD || unsaved)) {
                if (published && forgetRevision !== Infinity)
                    forgetRevision = Math.max(forgetRevision, published)
                else if (id === acceptedForget)
                    forgetRevision = published || Infinity
            }
            if (id === forgetId) forgetting = false
            // A write error has no revision. The service published the opt-out
            // before replying, so a fresh read also covers a skipped clear.
            // A rejected retry did not replace the opt-out we are measuring.
            if (unsaved && id === acceptedForget && api.revision) {
                api.readRevision(revision => {
                    if (id !== acceptedForget || !forgetRevision) return
                    if (id > clearedThrough && forgetRevision === Infinity) forgetRevision = revision
                    checkForLaterSave(revision)
                })
            }
            checkForLaterSave(forgetRevision)
        })
    }
    function checkForLaterSave(revision) {
        // Another widget may have saved a mode while this reply was on its way.
        const saved = rememberedHD && acceptedForget === forgetId ? api.revision : observedSave
        if (!forgetting && revision && saved >= revision) endOptOut()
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
                    return mic.api.translate("HD unavailable. Check PipeWire. Older services may also need FFmpeg.")
                return mic.api.translate("HD unavailable. Check PipeWire.")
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
