pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

ColumnLayout {
    id: mic
    required property Bridge api
    readonly property bool sides: api.supports("microphone")
    // Older services omit the flag and decide through hdMic alone.
    // A pair is not identified until its model arrives.
    readonly property bool recording: !!api.state.device?.model && api.state.device.model.recording !== false
    readonly property bool trial: api.ready && api.state.device?.model?.recording === false && !!api.state.hdMicTrial
    readonly property string phase: api.state.hdMic ?? (trial ? "off" : "")
    // A null phase means stereo is unavailable. Older services may omit HD altogether.
    readonly property bool showHD: phase !== "" || (recording && api.ready && api.state.hdMic === null)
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
        title: mic.api.translate("Microphone side")
    }
    property bool choosing: false
    // Beta 4 and earlier only accept hdMic. Beta 5 publishes rememberedHD even when null.
    readonly property bool singleCall: api.revision === 0 && rememberedHD === undefined
    // Keep an existing opt-out. Services without revisions lack the
    // WirePlumber version check, so leave switching to the system there.
    readonly property bool keepStereo: !trial && api.revision > 0 && rememberedHD !== "plain"
    // A reply to Forget can arrive after the user edits the open chooser.
    property var rememberChoice: null
    // Like picking an input on a Mac, enabling HD holds for later connections.
    // Forgetting the choice, or enabling HD without it, turns the default off until
    // a choice is saved again or the control session changes. Turning HD off does not.
    // Keep remembering opt-in on older services.
    property bool optedOut: false
    // The latest rejection restores the saved choice in the chooser. An earlier
    // Forget may still succeed, so wait for its reply before trusting a saved mode.
    readonly property bool remember: rememberChoice
        ?? (rememberedHD ? !pendingForgets.includes(forgetId) && api.revision >= forgetRevision
                         : api.revision > 0 && !optedOut)
    // Older services cannot distinguish a saved opt-out from a new pair.
    readonly property bool offerStandby: keepStereo && !rememberedHD
        && api.state.hdMicOfferStandby === true && api.state.hdMicKeepOn === false
    property bool standbyChoice: true
    property bool tryDictation: false
    readonly property bool trialPending: trialRequest.draft !== undefined
    ChoiceDraft {
        id: trialRequest
        api: mic.api
        setting: "tryHD"
        session: mic.trial ? mic.api.pickerSession : -1
        // Wait can skip an entire attempt and report the same failure again.
        onWaitingChanged: if (!waiting) mic.choosing = false
    }
    property bool advanced: false
    // Keep the switch in place if the user turns automatic selection off during setup.
    property bool showDefaultInput: false
    onChoosingChanged: {
        rememberChoice = null
        tryDictation = false
        // Reopening before Wait catches up must keep the submitted choice.
        standbyChoice = keepOn.pending ? keepOn.enabledValue : true
        advanced = false
        showDefaultInput = choosing && defaultInput.enabledValue
    }
    // Wait for the expanded layout before measuring how far the panel can scroll.
    onHeightChanged: if (choosing) Qt.callLater(revealSetup)
    function revealSetup() {
        if (!visible || !choosing) return
        let view = parent
        while (view && !(view instanceof Flickable)) view = view.parent
        if (!view) return
        const first = advanced ? advancedButton : hdHeader
        const top = first.mapToItem(view.contentItem, 0, 0).y - K.Units.largeSpacing
        const bottom = enableHD.mapToItem(view.contentItem, 0, enableHD.height).y + K.Units.largeSpacing
        const limit = Math.min(top, view.contentHeight - view.height)
        view.contentY = Math.max(0, Math.min(limit, Math.max(view.contentY, bottom - view.height)))
    }
    property var pendingForgets: []
    readonly property bool forgetting: pendingForgets.length > 0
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
    visible: sides || showHD || !!rememberedHD
    onPhaseChanged: choosing = false
    onTrialChanged: choosing = false
    onRecordingChanged: if (!recording) choosing = false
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
        visible: mic.sides
        Layout.fillWidth: true
        QQC.Label {
            id: label
            objectName: "micLabel"
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: {
                if (sideChoice.inFlight.length || sideChoice.pending || mic.api.settings.microphone !== undefined)
                    return sideChoice.label
                return sideChoice.title + " · " + (mic.savedSide == null ? mic.api.translate("default") : mic.api.translate("saved"))
            }
        }
        CommandButton {
            id: picker
            api: mic.api
            rightPadding: 8
            down: pressed || options.visible
            contentItem: PickerLabel {
                text: picker.caption
                textFormat: Text.AutoText
                font: picker.font
                expanded: options.visible
            }
            objectName: "micPicker"
            onVisibleChanged: if (!visible) options.close()
            enabled: visible
            Layout.minimumHeight: 40
            Layout.preferredWidth: Math.max(164, implicitWidth)
            Accessible.role: Accessible.ButtonMenu
            // Qt exposes Press for this role only with a handler.
            Accessible.onPressAction: if (picker.visible && picker.enabled) picker.clicked()
            text: mic.side
            Accessible.name: label.text + " · " + text
            onClicked: options.showMenu()
            SettingsMenu {
                id: options
                trigger: picker
                objectName: "micOptions"
                width: Math.max(implicitWidth, picker.width)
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
            }
        }
    }
    GridLayout {
        id: hdHeader
        visible: mic.showHD
        Layout.fillWidth: true
        columns: width < status.font.pixelSize * 20 ? 2 : 3
        columnSpacing: 10
        SymbolIcon {
            Layout.leftMargin: 6
            symbol: mic.api.micSymbol
            size: 22
            color: mic.api.capturing ? K.Theme.negativeTextColor : K.Theme.textColor
            Accessible.ignored: true
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 1
            QQC.Label {
                id: hdTitle
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                font.bold: true
                text: mic.api.translate("HD microphone")
            }
            QQC.Label {
                id: status
                objectName: "micStatus"
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                opacity: mic.api.capturing ? 1 : 0.8
                text: mic.api.micStatus || mic.api.translate(mic.trialPending ? "Preparing the microphone…" : "Experimental")
            }
        }
        SetupButton {
            id: hdAction
            objectName: "hdMic"
            Layout.columnSpan: hdHeader.columns === 2 ? 2 : 1
            Layout.fillWidth: hdHeader.columns === 2
            Layout.preferredWidth: Math.max(120, implicitWidth)
            enabled: visible && mic.phase !== "" && (mic.enabledHD || mic.recording || (mic.trial && !mic.trialPending))
            // Earlier demos only accept the single-call command.
            readonly property bool demoCall: !mic.trial && mic.api.state.demo === true && mic.api.state.hdMicOfferStandby === undefined
            title: mic.api.translate(mic.enabledHD ? "Turn off HD" : mic.choosing ? "Cancel"
                : demoCall ? "Enable HD" : mic.noAudio ? "Retry HD…" : mic.trial ? "Try HD…" : "Set up…")
            target: title
            Accessible.name: hdTitle.text + " · " + title
            Accessible.description: status.text + (hint.visible ? ". " + hint.text : "")
                + (result.visible ? ". " + result.text : "")
            onClicked: {
                if (mic.enabledHD) mic.api.stopMicrophone()
                else if (demoCall) mic.api.send("hdMic", 1)
                else mic.choosing = !mic.choosing
            }
        }
    }
    QQC.Label {
        id: hint
        objectName: "micHint"
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: !mic.choosing && text.length > 0
        color: mic.phase === "failed"
            ? BatteryText.readable(K.Theme.negativeTextColor, K.Theme.backgroundColor, K.Theme.textColor)
            : K.Theme.textColor
        text: {
            switch (mic.phase) {
            case "off":
                if (mic.recording && mic.rememberedHD)
                    return mic.api.translate("Automatic HD is enabled for these AirPods.")
                return mic.trial && !result.visible ? mic.api.translate("HD compatibility is unknown for these AirPods.") : ""
            case "": return mic.showHD ? mic.api.translate("HD needs stereo (A2DP). Close apps using the Bluetooth microphone, then try again.") : ""
            case "unmanaged":
            case "ready": {
                const unmanaged = mic.phase === "unmanaged"
                if (!mic.trial && mic.api.state.hdMicDefault && !mic.api.state.hdMicDefaultFailed) {
                    const routing = mic.api.translate("Apps using the system default may record from HD. Turn off HD to change this setting.")
                    return unmanaged ? routing + " " + mic.api.translate("The system manages automatic switching to hands-free mode.") : routing
                }
                return unmanaged ? mic.api.translate("Select PlasmaPods HD in your app. Automatic headset switching is managed by the system.")
                                 : mic.api.translate("Select PlasmaPods HD as the input in your app.")
            }
            case "failed":
                if (mic.noAudio)
                    return mic.api.translate("HD timed out waiting for audio. Retry HD or select the standard Bluetooth microphone in your app.")
                if (!mic.trial && mic.api.state.hdMicKeepOn === undefined && mic.api.state.hdMicDefault === undefined)
                    return mic.api.translate("HD unavailable. Check PipeWire. Older services may also need FFmpeg.")
                return mic.api.translate("HD unavailable. Check PipeWire.")
            default: return ""
            }
        }
    }
    QQC.Label {
        id: result
        objectName: "trialResult"
        Layout.fillWidth: true
        visible: text.length > 0 && !mic.choosing
        wrapMode: Text.Wrap
        text: {
            if (!mic.trial) return ""
            const audio = mic.api.state.hdMicTrial
            return [audio.aac ? mic.api.translate("HD audio received (AAC).") : "",
                    audio.opus ? mic.api.translate("Dictation audio received (Opus).") : ""].filter(Boolean).join(" ")
        }
    }
    QQC.Label {
        objectName: "hdDefaultWarning"
        Layout.fillWidth: true
        visible: mic.enabledHD && mic.api.state.hdMicDefaultFailed === true
        wrapMode: Text.Wrap
        text: mic.api.translate("Could not confirm HD as the default input. If you want HD as the default, select it in Sound settings.")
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
        available: !mic.trial && mic.phase !== "" && mic.api.state.hdMicKeepOn !== undefined
        visible: available && (mic.enabledHD || mic.api.state.hdMicKeepOn === true)
        symbol: "chronometer"
        text: mic.api.translate("Keep HD on between recordings")
        explanation: standby.explanation
    }
    component SetupButton: SettingsButton {
        api: mic.api
        minimumButtonHeight: 40
        Accessible.role: Accessible.Button
        Accessible.onPressAction: if (visible && enabled) clicked()
    }
    ColumnLayout {
        visible: mic.choosing
        enabled: visible
        Layout.fillWidth: true
        spacing: K.Units.smallSpacing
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
            text: mic.trial
                ? mic.api.translate("Apps can record from this input until you turn HD off or disconnect. This trial won’t start automatically.")
                : mic.singleCall
                ? mic.api.translate("Apps can record from HD for one call. Enable it again for the next call.")
                : mic.api.translate("Apps using this input can record even between calls. Turning off HD removes the input and stops automatic activation.")
        }
        Toggle {
            objectName: "rememberHD"
            api: mic.api
            visible: !mic.trial && !mic.singleCall
            enabled: visible && !keepOn.pending
            enabledValue: mic.remember
            text: mic.api.translate("Enable HD on reconnect")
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
            explanation: mic.api.translate("HD transmits for 60 seconds and, on most models, while playback continues. With no app listening, audio is discarded. Uses more battery.")
            onChange: value => mic.standbyChoice = value
        }
        SetupButton {
            id: advancedButton
            objectName: "advancedHD"
            visible: (defaultInput.available && !mic.showDefaultInput) || dictation.available
            flat: true
            icon.name: mic.advanced ? "arrow-up" : "arrow-down"
            title: mic.advanced ? mic.api.translate("Hide advanced options") : mic.api.translate("Advanced options")
            onClicked: mic.advanced = !mic.advanced
        }
        SettingToggle {
            id: defaultInput
            api: mic.api
            setting: "hdMicDefault"
            available: !mic.trial && mic.phase !== "" && !mic.enabledHD && mic.api.state.hdMicDefault !== undefined
            visible: available && (mic.showDefaultInput || mic.advanced)
            symbol: "audio-input-microphone"
            text: mic.api.translate("Make HD the default input when enabled")
            explanation: mic.api.translate("Saved immediately for these AirPods. Apps using the system default may record from HD.")
        }
        SettingToggle {
            id: dictation
            api: mic.api
            setting: "hdMicDictation"
            available: !mic.trial && mic.phase !== "" && !mic.enabledHD && mic.api.state.hdMicDictation !== undefined
            visible: available && mic.advanced
            symbol: "audio-input-microphone"
            text: mic.api.translate("Try dictation for Superwhisper")
            explanation: mic.api.translate("Experimental. Saved immediately for these AirPods. Dictation may include audio from just before recording. Uses regular HD if unavailable.")
        }
        Toggle {
            id: trialDictation
            objectName: "trialDictation"
            api: mic.api
            visible: mic.trial
            enabled: visible && !mic.trialPending
            enabledValue: mic.tryDictation
            text: dictation.text
            symbol: dictation.symbol
            explanation: mic.api.translate("Dictation may include audio from just before recording. Uses regular HD if unavailable.")
            onChange: value => mic.tryDictation = value
        }
        SetupButton {
            id: enableHD
            objectName: "enableHD"
            highlighted: true
            enabled: !mic.trialPending && !keepOn.pending && !defaultInput.sending && !dictation.sending
            title: mic.api.translate(mic.trial ? "Try HD for this connection" : "Enable HD microphone")
            Accessible.description: switching.text + " " + availability.text
                + (defaultInput.available && defaultInput.enabledValue ? " " + defaultInput.explanation : "")
                + (mic.trial ? (mic.tryDictation ? " " + trialDictation.explanation : "")
                    : keepOn.enabledValue || (mic.offerStandby && mic.standbyChoice) ? " " + standby.explanation : "")
            target: mic.trial ? "trial" + String(mic.tryDictation)
                : String(mic.singleCall) + String(mic.keepStereo) + String(mic.remember) + String(defaultInput.enabledValue) + String(dictation.enabledValue)
                + String(mic.offerStandby) + String(mic.standbyChoice) + String(keepOn.enabledValue)
            icon.name: "audio-input-microphone"
            onClicked: {
                const keyboard = visualFocus
                mic.start()
                if (keyboard && hdAction.enabled) hdAction.forceActiveFocus(Qt.BacktabFocusReason)
            }
        }
    }
    function start() {
        if (!visible || !choosing || !phase || enabledHD || !enableHD.enabled) return
        if (trial) {
            const hdOnly = 1, withDictation = 2
            trialRequest.select(tryDictation ? withDictation : hdOnly, accepted => {
                if (accepted && !trialRequest.waiting) mic.choosing = false
            })
            return
        }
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
                if (previous === forgetId) optedOut = false
                clearForget(0, previous)
            })
        } else {
            forget("sessionHD", mode, finishStandby)
        }
    }
    function endOptOut() {
        optedOut = false
        forgetRevision = 0
    }
    function clearForget(revision = 0, through = forgetId) {
        clearedThrough = Math.max(clearedThrough, through)
        pendingForgets = pendingForgets.filter(id => id > through)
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
        pendingForgets = pendingForgets.concat([id])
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
            // A successful retry supersedes earlier requests. A rejected one settles only itself.
            pendingForgets = pendingForgets.filter(other => applied ? other > id : other !== id)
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
}
