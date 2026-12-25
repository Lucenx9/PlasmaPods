pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 8

    HardwareToggle {
        setting: "optimized"
        api: view.api
        // The charge limit has no fallback. Only a Reading makes it available.
        visible: api.supports(setting) && api.state.device?.settings?.optimized !== undefined
        title: api.translate("Optimized charge limit")
        symbol: "battery-good-charging"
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
        // An explicit choice can match the default or retry an unconfirmed cycle.
        readonly property bool changed: selection !== (applied & available) || draftRevision === rejectedRevision ||
            (!appliedCycle.inFlight.length && (appliedCycle.pending
                ? appliedCycle.pending.state === "unconfirmed" : view.api.isDefault("cycle")))
        onVisibleChanged: if (!visible) draft = -1
        onAvailableChanged: if (draft >= 0) draft &= available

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
                    enabled: visible
                    text: view.api.translate(modelData[1])
                    checked: (cycle.selection & bit) !== 0
                    PairPressGuard { api: view.api; button: option; target: String(cycle.selection & option.bit) }
                    // Qt's default accessible toggle changes checked without updating the draft.
                    Accessible.onToggleAction: if (option.visible && option.enabled) option.clicked()
                    onClicked: {
                        cycle.draftRevision++
                        cycle.draft = cycle.selection ^ bit
                    }
                }
            }
        }
        RowLayout {
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: view.api.translate("Select at least two modes.")
            }
            CommandButton {
                objectName: "applyCycle"
                api: view.api
                target: String(cycle.selection)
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
        enabled: visible
        RowLayout {
            QQC.Label {
                objectName: "toneTitle"
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: chime.label
            }
            QQC.Label {
                objectName: "chimePercent"
                text: tone.known || (tone.modified && !tone.canceled)
                    ? Math.round(tone.canceled ? tone.targetValue : tone.value) + "%" : "—"
            }
        }
        HardwareChoice {
            id: chime
            api: view.api
            setting: "chime"
            title: view.api.translate("Tone volume")
        }
        PairSlider {
            id: tone
            objectName: "chime"
            Layout.fillWidth: true
            Accessible.name: chime.label
            Accessible.description: known ? "" : view.api.translate("Status unavailable")
            api: view.api
            inputSession: chime.session
            inFlight: chime.inFlight.length
            canReselect: chime.canReselect
            known: chime.value !== undefined
            opacity: known || (modified && !canceled) ? 1 : 0.6
            targetValue: chime.value ?? 0
            onSelected: amount => chime.select(amount)
        }
    }

    Repeater {
        model: [
            ["swipeInterval", "Swipe interval", ["Standard", "Longer", "Longest"], 1],
            ["hold", "Press and Hold", ["Standard", "Shorter", "Shortest"], 0],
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
            enabled: visible
            HardwareChoice {
                id: choice
                api: view.api
                setting: row.key
                title: view.api.translate(row.modelData[1])
            }
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: choice.label
            }
            Picker {
                id: picker
                inputSession: choice.session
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

    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: refresh.visible
        text: view.api.translate("Refresh to check which settings your AirPods are using.")
    }
    RefreshButton { id: refresh; api: view.api }
}
