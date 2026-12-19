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
        readonly property string device: view.api.ready ? view.api.current : ""
        readonly property int available: view.api.state.cycle_mask ?? 0
        readonly property int effectiveCycle: view.api.settings.cycle ?? -1
        readonly property int sentCycle: view.api.sent.cycle ?? -1
        readonly property int confirmedCycle: sentCycle >= 0
            ? -1 : view.api.state.device?.settings?.cycle ?? -1
        property int draft: -1
        property int revision: 0
        property var requests: []
        readonly property var latest: requests[requests.length - 1]
        // Returning to the reported cycle can undo an Apply that Wait hasn't delivered yet.
        readonly property bool changed: selection !== effectiveCycle ||
            (latest ? latest.value !== selection : view.api.isDefault("cycle"))
        onDraftChanged: revision++
        function reset() {
            draft = -1
            requests = []
            cycleReadback.stop()
        }
        ReadbackTimer {
            id: cycleReadback
            onTriggered: {
                cycle.requests = cycle.requests.slice(cycle.requests.indexOf(lastAccepted) + 1)
                if (cycle.revision === lastAccepted.revision) cycle.draft = -1
            }
        }
        readonly property int submittedCycle: latest?.value ?? effectiveCycle
        readonly property int selection: Math.max(0, draft < 0 ? submittedCycle : draft) & available
        // Leaving the page discards unsaved edits while Apply can still be in flight.
        onVisibleChanged: if (!visible) draft = -1
        onDeviceChanged: reset()
        onAvailableChanged: reset()
        onSentCycleChanged: if (latest?.value === sentCycle) latest.sent = true
        // A sent hint can precede a report for an earlier Apply.
        onConfirmedCycleChanged: {
            if (confirmedCycle < 0) return
            let index = requests.findIndex(request => request.value === confirmedCycle)
            if (index >= 0) {
                // Consecutive retries can share a report, but 14 → 6 → 14 needs both 14s.
                while (requests[index]?.value === confirmedCycle) ++index
                requests = requests.slice(index)
            } else if (latest) {
                // Wait can skip the sent hint. The saved target identifies the Apply,
                // but only the changed device report supplies its actual value.
                const saved = view.api.state.savedControls?.cycle
                const applied = latest.sent || saved === latest.value ? latest : cycleReadback.lastAccepted
                index = requests.indexOf(applied)
                if (index < 0) return
                if (revision === applied.revision) draft = -1
                requests = requests.slice(index + 1)
            }
            if (!requests.length && confirmedCycle === draft) draft = -1
        }

        function apply() {
            const request = {value: selection, revision: ++revision}
            requests = requests.concat([request])
            view.api.send("cycle", request.value, accepted => {
                if (!accepted) {
                    requests = requests.filter(item => item !== request)
                    return
                }
                if (revision === request.revision && requests.length === 1 &&
                        effectiveCycle === request.value && view.api.isDefault("cycle")) reset()
                else cycleReadback.startFor(request, requests)
            })
        }

        ControlTitle {
            font.bold: true
            objectName: "cycleTitle"
            setting: "cycle"
            title: view.api.translate("Listening mode cycle") + (cycle.effectiveCycle < 0 ? " · —" : "")
            submitted: cycle.latest === cycleReadback.lastAccepted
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
        SettingToggle {
            required property var modelData
            api: view.api
            setting: modelData[0]
            visible: api.supports(setting)
            text: api.label(setting, api.translate(modelData[1]), awaitingReport)
            symbol: modelData[2]
            known: api.settings[setting] !== undefined
            deviceSetting: true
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
            ControlTitle {
                id: title
                setting: row.key
                title: view.api.translate(row.modelData[1])
                submitted: picker.submittedIndex >= 0 && !picker.sending
            }
            SettingPicker {
                id: picker
                api: view.api
                objectName: row.key
                Accessible.name: title.text
                Layout.fillWidth: row.columns === 1
                Layout.preferredWidth: Math.max(150, implicitWidth)
                implicitContentWidthPolicy: QQC.ComboBox.WidestText
                model: row.modelData[2].map(label => view.api.translate(label))
                reportedIndex: (view.api.settings[row.key] ?? row.first - 1) - row.first
                confirmedIndex: deviceReport?.index ?? -1
                deviceReport: {
                    const state = view.api.state
                    const value = state.device?.settings?.[row.key]
                    if (value === undefined || state.device.sent?.[row.key] !== undefined) return null
                    const saved = state.savedControls?.[row.key] ?? row.first - 1
                    return {index: value - row.first, savedIndex: saved - row.first}
                }
                displayText: currentIndex < 0 ? "—" : currentText
                onActivated: i => submit(row.key, i + row.first, i)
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
