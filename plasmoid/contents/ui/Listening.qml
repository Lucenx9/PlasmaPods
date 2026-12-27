import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 7

    HardwareChoice {
        id: adaptive
        api: root.api
        setting: "level"
        title: root.api.translate("Ambient noise allowed")
    }

    function unconfirmedPermission(key) {
        const pending = api.state.device?.pendingEdits?.[key]?.value ?? api.sent?.[key]
        return api.ready && api.supports(key) && (pending ?? api.settings[key]) === 1
            && (pending !== undefined || api.state.device?.settings?.[key] === undefined)
    }

    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        font.bold: true
        text: {
            const title = root.api.translate("Noise Control")
            const saved = root.api.state.savedControls?.mode
            if (!saved || root.api.listeningMode !== undefined) return title
            const names = ["", "Off", "Noise Cancellation", "Transparency", "Adaptive"]
            return title + " · " + root.api.translate(names[saved]) + " · " + root.api.translate("saved")
        }
    }
    RowLayout {
        id: modes
        Layout.fillWidth: true
        spacing: 3
        readonly property var choices: [
            [1, root.api.translate("Off"), "off"],
            [3, root.api.translate("Transparency"), "trans"],
            [4, root.api.translate("Adaptive"), "adaptive"],
            [2, root.api.translate("ANC"), "anc"]
        ]
        function shown(mode) { return mode !== 4 || root.api.supports("level") }
        // Equal buttons read as one control. A caption wider than the equal share keeps its own width.
        readonly property real share: {
            const minimums = []
            for (let i = 0; i < buttons.count; i++) {
                const button = buttons.itemAt(i)
                if (button && shown(button.mode)) minimums.push(button.captionWidth)
            }
            minimums.sort((a, b) => b - a)
            let space = width - spacing * (minimums.length - 1)
            let count = minimums.length
            for (const width of minimums) {
                if (width <= space / count) break
                space -= width
                count--
            }
            return count ? space / count : 0
        }
        Repeater {
            id: buttons
            model: modes.choices
            QQC.AbstractButton {
                id: choice
                required property var modelData
                readonly property int mode: modelData[0]
                readonly property bool selected: root.api.listeningMode === mode
                visible: modes.shown(mode)
                objectName: "mode"+mode
                text: modelData[1]
                Layout.fillWidth: true
                // Reserve the selected caption's width even before the user switches modes.
                QQC.Label {
                    id: selectedCaption
                    visible: false
                    text: choice.text
                    font.bold: true
                    font.pixelSize: 12
                }
                readonly property int captionWidth: Math.ceil(selectedCaption.implicitWidth) + 8
                Layout.minimumWidth: captionWidth
                Layout.preferredWidth: Math.max(Layout.minimumWidth, modes.share)
                Layout.preferredHeight: 67
                enabled: !root.api.modePending && (root.api.state.modes ?? []).includes(mode)
                opacity: enabled ? 1 : 0.65
                // Screen readers never announce the checked state of a plain button.
                Accessible.role: Accessible.RadioButton
                Accessible.name: mode === 2 ? root.api.translate("Noise Cancellation") : text
                Accessible.description: mode === 1 ? root.api.offModeWarning : ""
                // Qt copies the native checked state when accessibility starts.
                checked: selected
                Accessible.checked: checked
                // Qt's default accessible toggle marks a second mode without sending it.
                Accessible.onToggleAction: if (choice.visible && choice.enabled) choice.clicked()
                PairPressGuard { api: root.api; button: choice }
                // Disabling the focused button while the edit is pending resets Qt's focus reason.
                property int keyboardReason: Qt.OtherFocusReason
                onClicked: root.api.modeChoice.select(mode)
                onVisualFocusChanged: {
                    if (enabled) keyboardReason = visualFocus ? focusReason : Qt.OtherFocusReason
                }
                onFocusChanged: if (!focus) keyboardReason = Qt.OtherFocusReason
                onEnabledChanged: {
                    if (!enabled) return
                    if (!activeFocus) keyboardReason = Qt.OtherFocusReason
                    else if (keyboardReason !== Qt.OtherFocusReason) focusReason = keyboardReason
                }
                background: Rectangle {
                    radius: 8
                    color: choice.down ? Qt.alpha(K.Theme.highlightColor, 0.32)
                         : choice.selected ? Qt.alpha(K.Theme.highlightColor, 0.21)
                         : Qt.alpha(K.Theme.textColor, choice.hovered ? 0.1 : 0.045)
                    border.width: choice.visualFocus ? 2 : 1
                    border.color: choice.visualFocus ? Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
                                : choice.selected ? K.Theme.highlightColor : "transparent"
                }
                contentItem: ColumnLayout {
                    spacing: 3
                    SymbolIcon {
                        Layout.alignment: Qt.AlignHCenter | Qt.AlignBottom
                        symbol: Qt.resolvedUrl("../images/"+choice.modelData[2]+".svg")
                        size: 23
                        color: choice.selected ? root.K.Theme.linkColor : root.K.Theme.textColor
                    }
                    QQC.Label {
                        id: label
                        Layout.alignment: Qt.AlignHCenter | Qt.AlignTop
                        text: choice.text
                        color: root.K.Theme.textColor
                        font.bold: choice.selected
                        font.pixelSize: 12
                    }
                }
            }
        }
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.offModeWarning
        visible: text.length > 0 && root.api.state.device?.settings?.mode === 1
    }
    RowLayout {
        objectName: "adaptiveLevel"
        visible: root.api.supports("level") && root.api.settings.mode === 4 && adaptive.value !== undefined
        enabled: visible
        QQC.Label { text: root.api.translate("Less noise"); font.pixelSize: 12 }
        PairSlider {
            objectName: "noiseAllowed"
            Layout.fillWidth: true
            api: root.api
            Accessible.name: adaptive.label
            targetValue: 100 - (adaptive.value ?? 0)
            live: false
            inputSession: adaptive.session
            inFlight: adaptive.inFlight.length
            canReselect: adaptive.canReselect
            onSelected: amount => adaptive.select(100 - amount)
        }
        QQC.Label { text: root.api.translate("More noise"); font.pixelSize: 12 }
    }
    QQC.Label {
        objectName: "listeningFeedback"
        visible: text.length > 0
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.modePending ? root.api.translate("Waiting for AirPods…") :
              root.api.state.device?.worn === 1 && root.unconfirmedPermission("one") ?
                  (root.api.state.device?.pendingEdits?.one?.state !== "unconfirmed" ?
                      root.api.translate("AirPods haven’t confirmed noise cancellation with one AirPod.") :
                   root.api.state.canRefreshOne ? root.api.translate("Choose Refresh controls in Audio and playback to check noise cancellation with one AirPod.")
                      : root.api.oneRefreshUnavailable) :
              root.unconfirmedPermission("allowOff") ?
                  root.api.translate("AirPods haven’t confirmed that Off mode is available.") :
              root.api.ready && root.api.supports("one") && !(root.api.state.modes ?? []).includes(2) ?
                  root.api.translate("Wear both AirPods or turn on Noise Cancellation with One AirPod in Audio and playback.") :
              root.api.settings.mode === 4 && adaptive.pending?.state === "sent" ? root.api.translate("Adaptive level sent") :
              root.api.settings.mode === 4 && (root.api.state.device?.settings?.level === undefined ||
                                                adaptive.pending) ? adaptive.label : ""
    }
}
