pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: page
    required property Bridge api
    readonly property bool recording: !!api.state.history_enabled
    readonly property var history: api.state.history
    readonly property var samples: history?.samples ?? []
    readonly property var parts: api.headphones ? [api.translate("Headphones")] :
        [api.translate("Left"), api.translate("Right"), api.translate("Case")]
    readonly property int buds: api.headphones ? 1 : 2
    readonly property bool hasReadings: recording && samples.length > 0
    readonly property bool hasEstimates: !!history?.minutes?.some(value => value != null)
    readonly property bool canClear: hasReadings || !!history?.unavailable
    spacing: 8

    function duration(minutes) {
        if (minutes == null) return "—"
        const hours = Math.floor(minutes / 60)
        const rest = minutes % 60
        // Keep each number and its unit together at large font sizes.
        if (!hours) return "≈\u202f" + rest + "\u202fmin"
        return "≈\u202f" + hours + "\u202fh" + (rest ? " " + rest + "\u202fmin" : "")
    }

    function drain(index) {
        const rate = history?.consumption?.[index]
        return rate == null ? "—" : rate + "%/h"
    }

    SettingRequest {
        id: save
        api: page.api
        setting: "history"
        reported: page.recording ? 1 : 0
    }
    Toggle {
        id: toggle
        objectName: "history"
        api: page.api
        symbol: Qt.resolvedUrl("../images/chart.svg")
        text: api.translate("Save battery history")
        enabledValue: save.value
        Accessible.description: privacy.text
        // A rejected request can undo the switch while its reversal is open.
        onEnabledValueChanged: if (confirm.visible) confirm.close()
        onChange: value => {
            // Restarting after a failed deletion also removes the old file.
            if (page.canClear) confirm.ask(value)
            else save.submit(value)
        }
    }
    QQC.Label {
        id: privacy
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: page.api.translate("Up to 48 readings per pair on this computer. Turning this off deletes them.")
        opacity: 0.85
    }
    QQC.Label {
        visible: !!page.history?.unavailable || (page.recording && !page.samples.length)
        text: page.api.translate(page.history?.unavailable ? "Battery history unavailable" : "No readings yet")
        wrapMode: Text.Wrap
        Layout.fillWidth: true
    }
    ColumnLayout {
        Layout.fillWidth: true
        visible: page.hasReadings
        spacing: 8
        K.Separator { Layout.fillWidth: true }
        Loader {
            Layout.fillWidth: true
            active: visible
            sourceComponent: HistoryChart {
                api: page.api
                samples: page.samples
                parts: page.parts
            }
        }
        K.Separator { Layout.fillWidth: true }
        GridLayout {
            id: estimates
            // Measure the columns independently of the space the layout is given.
            FontMetrics { id: metrics; font: now.font }
            function columnWidth(title, value) {
                let width = title.implicitWidth
                for (let i = 0; i < page.buds; ++i)
                    width = Math.max(width, metrics.advanceWidth(value(i)))
                return Math.ceil(width)
            }
            readonly property real requiredWidth: 2 * columnSpacing + Math.ceil(timeTitle.implicitWidth)
                + columnWidth(now, i => page.parts[i]) + columnWidth(drainTitle, i => page.drain(i))
            visible: page.hasEstimates && requiredWidth <= page.width
            Layout.minimumWidth: 0
            Layout.fillWidth: true
            flow: GridLayout.TopToBottom
            rows: 1 + page.buds
            columnSpacing: 6
            QQC.Label { id: now; text: page.api.translate("Now"); opacity: 0.8 }
            Repeater {
                model: page.buds
                QQC.Label {
                    required property int index
                    text: page.parts[index] ?? ""
                }
            }
            QQC.Label {
                id: timeTitle
                text: page.api.translate("Time left")
                opacity: 0.8
                Layout.alignment: Qt.AlignHCenter
            }
            Repeater {
                model: page.buds
                QQC.Label {
                    required property int index
                    objectName: "runtime" + index
                    text: page.duration(page.history?.minutes?.[index])
                    Accessible.name: page.parts[index] + " · " + timeTitle.text + " " + text
                    font.bold: true
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                }
            }
            QQC.Label {
                id: drainTitle
                text: page.api.translate("Drain")
                opacity: 0.8
                Layout.alignment: Qt.AlignRight
            }
            Repeater {
                model: page.buds
                QQC.Label {
                    required property int index
                    objectName: "usage" + index
                    text: page.drain(index)
                    Accessible.name: page.parts[index] + " · " + drainTitle.text + " " + text
                    Layout.alignment: Qt.AlignRight
                }
            }
        }
        // Keep the user's font size when three columns would widen the chart.
        Repeater {
            model: page.buds
            QQC.Label {
                required property int index
                objectName: "estimate" + index
                visible: page.hasEstimates && !estimates.visible
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: now.text + " · " + page.parts[index] + "\n"
                    + timeTitle.text + "  " + page.duration(page.history?.minutes?.[index]).replace(" ", "\u00a0") + "\n"
                    + drainTitle.text + "  " + page.drain(index)
            }
        }
        QQC.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            visible: !page.hasEstimates
            text: page.api.translate("Estimates need at least 3 readings, 15 minutes of discharge and a drop of 3 percentage points.")
            opacity: 0.85
        }
        K.Separator { Layout.fillWidth: true }
    }
    SettingsButton {
        id: clear
        objectName: "clearHistory"
        api: page.api
        visible: page.canClear
        enabled: visible && !save.latest
        Layout.maximumWidth: implicitWidth + 16
        title: page.api.translate("Clear history…")
        icon.name: "edit-delete"
        icon.color: enabled ? K.Theme.negativeTextColor : ink
        onClicked: confirm.ask(null)
    }

    onVisibleChanged: if (!visible) confirm.close()
    onCanClearChanged: if (!canClear) confirm.close()
    onRecordingChanged: confirm.close()
    Connections {
        target: page.api
        function onPickerSessionChanged() { confirm.close() }
    }
    QQC.Dialog {
        id: confirm
        objectName: "confirmHistory"
        property int session: -1
        property Item keyboardTarget
        // null clears readings without changing the opt-in.
        property var newSetting: null
        function ask(value) {
            const trigger = value === null ? clear : toggle
            keyboardTarget = trigger.visualFocus ? trigger : null
            session = page.api.pickerSession
            newSetting = value
            open()
        }
        parent: QQC.Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(360, (parent?.width ?? 335) - 24)
        modal: true
        focus: true
        title: page.api.translate(newSetting === null ? "Clear history?" :
            newSetting ? "Start over?" : "Turn off history?")
        onOpened: {
            warning.contentY = 0
            cancel.forceActiveFocus(Qt.TabFocusReason)
            cancel.focusReason = Qt.TabFocusReason
        }
        onClosed: {
            if (session !== page.api.pickerSession || !keyboardTarget?.visible) return
            keyboardTarget.forceActiveFocus(Qt.TabFocusReason)
            keyboardTarget.focusReason = Qt.TabFocusReason
        }
        onAccepted: {
            if (!opened || session !== page.api.pickerSession || !page.visible || !page.canClear) return
            // Clearing the last reading removes the button that opened the dialog.
            if (keyboardTarget) keyboardTarget = toggle
            if (newSetting === null) page.api.send("clearHistory", 1)
            else save.submit(newSetting)
        }
        contentItem: ColumnLayout {
            spacing: 10
            Keys.onUpPressed: scrollBar.decrease()
            Keys.onDownPressed: scrollBar.increase()
            QQC.Label {
                objectName: "historyPair"
                Layout.fillWidth: true
                text: page.api.currentPairName
                textFormat: Text.PlainText
                elide: Text.ElideMiddle
                font.bold: true
            }
            Flickable {
                id: warning
                objectName: "historyWarning"
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitHeight: contentHeight
                contentHeight: message.implicitHeight
                clip: true
                QQC.ScrollBar.vertical: QQC.ScrollBar { id: scrollBar }
                QQC.Label {
                    id: message
                    width: Math.max(0, confirm.availableWidth - scrollBar.implicitWidth)
                    wrapMode: Text.Wrap
                    text: page.api.translate(confirm.newSetting === null
                        ? (page.recording ? "All saved readings will be deleted. New readings will still be saved."
                                          : "Any remaining readings will be deleted. History will stay off.")
                        : (confirm.newSetting ? "Any remaining readings will be deleted before saving new ones."
                                              : "All saved readings will be deleted and no new readings will be saved."))
                }
            }
            GridLayout {
                Layout.alignment: Qt.AlignRight
                columns: cancel.implicitWidth + erase.implicitWidth + columnSpacing <= confirm.availableWidth ? 2 : 1
                CommandButton {
                    id: cancel
                    objectName: "cancelHistory"
                    api: page.api
                    Layout.minimumHeight: 36
                    text: page.api.translate("Cancel")
                    onClicked: confirm.reject()
                }
                CommandButton {
                    id: erase
                    objectName: "eraseHistory"
                    api: page.api
                    Layout.minimumHeight: 36
                    icon.name: "edit-delete"
                    icon.color: enabled ? K.Theme.negativeTextColor : ink
                    text: page.api.translate(confirm.newSetting === null ? "Clear" :
                        confirm.newSetting ? "Start over" : "Turn off")
                    onClicked: confirm.accept()
                }
            }
        }
    }
}
