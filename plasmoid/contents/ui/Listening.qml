import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 7

    HardwareChoice {
        id: adaptive
        api: root.api
        setting: "level"
        title: root.api.translate("Adaptive noise reduction")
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
    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 67
        radius: 11
        color: Qt.alpha(K.Theme.textColor, 0.055)
        RowLayout {
            id: modes
            anchors.fill: parent
            spacing: 0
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
                    // Keep four pixels on each side inside the mode's own frame.
                    readonly property int captionWidth: Math.ceil(selectedCaption.implicitWidth) + 8 + leftInset + rightInset
                    Layout.minimumWidth: captionWidth
                    Layout.preferredWidth: Math.max(Layout.minimumWidth, modes.share)
                    Layout.fillHeight: true
                    leftInset: mode === 1 ? 3 : 1
                    rightInset: mode === 2 ? 3 : 1
                    topInset: 3
                    bottomInset: 3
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
                    background: ControlSurface {
                        id: surface
                        control: choice
                        radius: 8
                        down: choice.down
                        emphasized: choice.selected
                        flat: !choice.selected
                    }
                    contentItem: ColumnLayout {
                        spacing: 3
                        SymbolIcon {
                            Layout.alignment: Qt.AlignHCenter | Qt.AlignBottom
                            symbol: Qt.resolvedUrl("../images/"+choice.modelData[2]+".svg")
                            size: 23
                            color: choice.selected
                                ? BatteryText.readable(root.K.Theme.linkColor, surface.color, root.K.Theme.textColor)
                                : root.K.Theme.textColor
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
        QQC.Label { text: root.api.translate("More noise"); font.pixelSize: 12 }
        PairSlider {
            objectName: "noiseAllowed"
            Layout.fillWidth: true
            api: root.api
            Accessible.name: adaptive.label
            targetValue: adaptive.value ?? 0
            live: false
            inputSession: adaptive.session
            inFlight: adaptive.inFlight.length
            canReselect: adaptive.canReselect
            onSelected: amount => adaptive.select(amount)
        }
        QQC.Label { text: root.api.translate("Less noise"); font.pixelSize: 12 }
    }
    QQC.Label {
        objectName: "listeningFeedback"
        visible: text.length > 0
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        // Beta 9 and older services wait for a Reading before they unlock ANC.
        readonly property bool oneAllowed: (root.api.state.device?.pendingEdits?.one?.value ??
            root.api.sent?.one ?? root.api.settings.one) === 1
        text: root.api.ready && root.api.supports("one") && !oneAllowed && !(root.api.state.modes ?? []).includes(2) ?
                  root.api.translate("Wear both AirPods or turn on Noise Cancellation with One AirPod in Audio and playback.") :
              root.api.settings.mode === 4 && adaptive.statusText ? adaptive.label : ""
    }
}
