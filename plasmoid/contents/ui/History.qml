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
    spacing: 8

    SettingToggle {
        setting: "history"
        api: page.api
        symbol: "office-chart-line"
        text: api.translate("Save battery history")
        reported: page.recording ? 1 : 0
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: page.api.translate("Stores up to 48 readings on this computer for this pair. Turning this off deletes them.")
        opacity: 0.85
    }
    QQC.Label {
        visible: !!page.history?.unavailable || (page.recording && !page.samples.length)
        text: page.api.translate(page.history?.unavailable ? "Battery history unavailable" : "No readings yet")
        wrapMode: Text.Wrap
        Layout.fillWidth: true
    }
    QQC.Button {
        id: clearHistory
        objectName: "clearHistory"
        visible: !!page.history?.unavailable || (page.recording && page.samples.length > 0)
        enabled: visible
        text: page.api.translate("Clear history")
        icon.name: "edit-clear-history"
        PairPressGuard { api: page.api; button: clearHistory }
        onClicked: page.api.send("clearHistory", 1)
    }
    ColumnLayout {
        Layout.fillWidth: true
        visible: page.recording && page.samples.length > 0
        K.Separator { Layout.fillWidth: true }
        GridLayout {
            Layout.fillWidth: true
            columns: 1 + page.buds
            columnSpacing: 12
            QQC.Label { text: ""; Layout.fillWidth: true }
            Repeater {
                model: page.buds
                QQC.Label {
                    required property int index
                    text: page.parts[index] ?? ""
                    font.bold: true
                    Layout.alignment: Qt.AlignRight
                }
            }
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: page.api.translate("Consumption")
            }
            Repeater {
                model: page.buds
                QQC.Label {
                    required property int index
                    readonly property var rate: page.history?.consumption?.[index]
                    objectName: "usage" + index
                    text: rate == null ? "—" : rate + "%/h"
                    Layout.alignment: Qt.AlignRight
                }
            }
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: page.api.translate("Estimated time left")
            }
            Repeater {
                model: page.buds
                QQC.Label {
                    required property int index
                    readonly property var minutes: page.history?.minutes?.[index]
                    objectName: "runtime" + index
                    text: minutes == null ? "—" : "≈ " + minutes + " min"
                    Layout.alignment: Qt.AlignRight
                }
            }
        }
        QQC.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            id: estimateHint
            visible: !page.history?.minutes?.some(value => value != null)
            text: page.api.translate("Estimates need at least 3 readings over 15 minutes of discharge.")
            opacity: 0.85
        }
        K.Separator { Layout.fillWidth: true }

        Loader {
            Layout.fillWidth: true
            active: visible
            sourceComponent: HistoryChart {
                api: page.api
                samples: page.samples
                parts: page.parts
                compact: estimateHint.visible
            }
        }
    }
}
