pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 8

    component ControlTitle: QQC.Label {
        required property string setting
        required property string title
        required property bool submitted
        // A reconnect can send a saved choice without a local edit.
        readonly property int sent: view.api.sent[setting] ?? -1
        readonly property string pair: view.api.ready ? view.api.current : ""
        onSentChanged: if (sent >= 0) readback.restart()
        onPairChanged: if (sent >= 0) readback.restart()
        ReadbackTimer { id: readback }
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: view.api.label(setting, title, submitted || (sent >= 0 && readback.running))
    }

    SettingToggle {
        setting: "optimized"
        api: view.api
        readonly property var confirmed: api.state.device?.settings?.optimized
        visible: api.supports("optimized") && confirmed !== undefined
        text: api.label("optimized", api.translate("Optimized charge limit"), awaitingReport)
        symbol: "battery-good-charging"
        // The charge limit has no fallback. Only a report establishes its value.
        deviceSetting: true
        displayValue: confirmed ?? -1
    }

    ColumnLayout {
        id: cycle
        visible: view.api.supports("cycle")
        Layout.fillWidth: true
        readonly property int available: view.api.state.cycle_mask ?? 0
        readonly property int applied: appliedCycle.value ?? -1
        property int draft: -1
        property int draftRevision: 0
        // A matching Reading does not prevent retrying a rejected Apply.
        property int rejectedRevision: -1
        readonly property int selection: Math.max(0, draft < 0 ? applied : draft) & available
        // An explicit choice can match the default, but never resend an outstanding Apply.
        readonly property bool changed: selection !== applied || draftRevision === rejectedRevision ||
            (!appliedCycle.inFlight.length && !appliedCycle.pending && view.api.isDefault("cycle"))
        onDraftChanged: draftRevision++
        onVisibleChanged: if (!visible) draft = -1
        onAvailableChanged: draft = -1

        function apply() {
            const submitted = ++draftRevision
            appliedCycle.select(selection, accepted => {
                if (draftRevision !== submitted) return
                if (accepted) draft = -1
                else rejectedRevision = submitted
            })
        }

        HardwareChoice {
            id: appliedCycle
            api: view.api
            setting: "cycle"
            title: view.api.translate("Listening mode cycle") + (cycle.applied < 0 ? " · —" : "")
            onSessionChanged: cycle.draft = -1
        }
        QQC.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            font.bold: true
            objectName: "cycleTitle"
            text: appliedCycle.label
        }
        GridLayout {
            columns: 2
            Layout.fillWidth: true
            Repeater {
                model: [[2,"ANC"], [4,"Transparency"], [8,"Adaptive"], [1,"Off"]]
                QQC.CheckBox {
                    id: option
                    required property var modelData
                    readonly property int bit: modelData[0]
                    objectName: "cycle" + bit
                    Layout.fillWidth: true
                    visible: (cycle.available & bit) !== 0
                    text: view.api.translate(modelData[1])
                    checked: (cycle.selection & bit) !== 0
                    // Qt's default accessible toggle changes checked without updating the draft.
                    Accessible.onToggleAction: if (option.visible && option.enabled) option.clicked()
                    onClicked: cycle.draft = cycle.selection ^ bit
                }
            }
        }
        RowLayout {
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: view.api.translate("Select at least two modes.")
            }
            QQC.Button {
                objectName: "applyCycle"
                text: view.api.translate("Apply")
                enabled: cycle.draft >= 0 && cycle.changed &&
                    (cycle.selection & (cycle.selection - 1)) !== 0
                onClicked: cycle.apply()
            }
        }
        K.Separator { Layout.fillWidth: true }
    }

    Repeater {
        model: [
            ["swipe", "Swipe for volume", "audio-volume-high"],
            ["crown", "Reverse Digital Crown direction", "object-rotate-right"]
        ]
        HardwareToggle {
            required property var modelData
            api: view.api
            setting: modelData[0]
            title: api.translate(modelData[1])
            symbol: modelData[2]
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: view.api.supports("chime")
        RowLayout {
            ControlTitle {
                id: toneTitle
                objectName: "toneTitle"
                setting: "chime"
                title: view.api.translate("Tone volume")
                submitted: !!tone.latest && tone.awaitingReport
            }
            QQC.Label {
                objectName: "chimePercent"
                text: tone.known || tone.modified ? Math.round(tone.value) + "%" : "—"
            }
        }
        PairSlider {
            id: tone
            objectName: "chime"
            Layout.fillWidth: true
            Accessible.name: toneTitle.text
            Accessible.description: known ? "" : view.api.translate("Status unavailable")
            api: view.api
            setting: "chime"
            known: view.api.settings.chime !== undefined
            opacity: known || modified ? 1 : 0.6
            reportedValue: view.api.settings.chime ?? 0
        }
    }

    Repeater {
        model: [
            ["swipeInterval", "Swipe interval", ["Standard", "Longer", "Longest"], 1],
            ["hold", "Press and Hold", ["Standard", "Short", "Shorter"], 0],
            ["press", "Press speed", ["Standard", "Slower", "Slowest"], 0],
            ["calls", "Single press on a call", ["Mute/unmute", "End call"], 0]
        ]
        GridLayout {
            id: row
            columns: view.width < K.Theme.defaultFont.pixelSize * 20 ? 1 : 2
            required property var modelData
            readonly property string key: modelData[0]
            readonly property int first: modelData[3]
            Layout.fillWidth: true
            visible: view.api.supports(key)
            HardwareChoice {
                id: choice
                api: view.api
                setting: row.key
                title: view.api.translate(row.modelData[1])
                onSessionChanged: if (picker.popup?.visible) picker.popup.close()
            }
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: choice.label
            }
            Picker {
                id: picker
                objectName: row.key
                Accessible.name: choice.label
                Layout.fillWidth: row.columns === 1
                Layout.preferredWidth: Math.max(150, implicitWidth)
                implicitContentWidthPolicy: QQC.ComboBox.WidestText
                model: row.modelData[2].map(label => view.api.translate(label))
                readonly property int selection: (choice.value ?? row.first - 1) - row.first
                currentIndex: selection
                displayText: currentIndex < 0 ? "—" : currentText
                // Translation resets the model. Return can also activate a fading popup.
                onModelChanged: currentIndex = Qt.binding(() => selection)
                onActivated: i => {
                    currentIndex = Qt.binding(() => selection)
                    if (!closing) choice.select(i + row.first)
                }
            }
            QQC.Label {
                objectName: row.key === "calls" ? "doublePressAction" : ""
                Layout.columnSpan: row.columns
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                visible: row.key === "calls" && picker.currentIndex >= 0
                text: picker.currentIndex === 1 ? view.api.translate("Press twice to mute or unmute.") :
                    view.api.translate("Press twice to end the call.")
            }
        }
    }
}
