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
    readonly property string side: choices[sideRequest.value]
    SettingRequest {
        id: sideRequest
        api: mic.api
        setting: "microphone"
        available: mic.sides
        deviceSetting: true
        displayValue: mic.api.settings.microphone ?? mic.savedSide ?? 0
    }
    property bool choosing: false
    readonly property int plainMode: 1
    readonly property int stereoMode: 2
    // A reply to Forget can arrive after the user edits the open chooser.
    property var rememberChoice: null
    readonly property bool remember: rememberChoice ?? (!!rememberedHD && !forgetting)
    onChoosingChanged: rememberChoice = null
    property bool forgetting: false
    property int forgetId: 0
    readonly property var rememberedHD: api.state.rememberedHD
    onRememberedHDChanged: if (!rememberedHD) forgetting = false
    visible: sides || phase !== "" || !!rememberedHD
        || (recording && api.ready && api.state.hdMic === null)
    onPhaseChanged: choosing = false
    Layout.fillWidth: true
    spacing: K.Units.smallSpacing

    Connections {
        target: mic.api
        function onCurrentChanged() { mic.forgetting = false; mic.choosing = false; options.close() }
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
                const title = mic.api.translate("Microphone")
                if (!mic.sides || sideRequest.awaitingReport || mic.api.settings.microphone !== undefined)
                    return mic.api.label("microphone", title, sideRequest.awaitingReport)
                return title + " · " + (mic.savedSide == null ? mic.api.translate("default") : mic.api.translate("saved"))
            }
        }
        QQC.Button {
            id: picker
            objectName: "micPicker"
            visible: mic.sides || mic.recording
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
                        checked: sideRequest.value === index
                        onTriggered: {
                            checked = Qt.binding(() => sideRequest.value === index)
                            // A displayed fallback still needs an explicit choice to be saved.
                            const unchanged = sideRequest.latest ? sideRequest.value === index
                                : mic.api.settings.microphone === index && mic.savedSide === index
                            if (!unchanged) sideRequest.submit(index)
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
        SettingsButton {
            objectName: "keepStereo"
            title: mic.api.translate("Enable HD and keep stereo")
            onClicked: mic.start(mic.stereoMode)
        }
        SettingsButton {
            objectName: "plainHD"
            title: mic.api.translate("Enable HD without changes")
            onClicked: mic.start(mic.plainMode)
        }
        SettingsButton {
            objectName: "cancelHD"
            title: mic.api.translate("Cancel")
            onClicked: mic.choosing = false
        }
    }
    function start(mode) {
        if (!visible || !choosing || !phase || enabledHD) return
        const persist = remember
        choosing = false
        if (persist) {
            forgetting = false
            api.send("rememberHD", mode)
        } else {
            forget("sessionHD", mode)
        }
    }
    // Both Forget and a session-only start clear the saved mode. The chooser
    // can reopen before the service publishes that change.
    function forget(command, value) {
        const id = ++forgetId
        rememberChoice = null
        forgetting = !!rememberedHD
        api.send(command, value, done => {
            if (!done && id === forgetId) forgetting = false
        })
    }
    SettingsButton {
        objectName: "forgetHD"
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
            case "failed": return mic.noAudio
                ? mic.api.translate("HD timed out before any audio was decoded. Retry HD or select the standard Bluetooth microphone in your app.")
                : mic.api.translate("HD unavailable. Check PipeWire and FFmpeg or try HD without changes.")
            default: return ""
            }
        }
    }
    SettingsButton {
        objectName: "retryHD"
        visible: mic.noAudio && !mic.choosing
        enabled: visible
        title: mic.api.translate("Retry HD")
        onClicked: mic.choosing = true
    }
}
