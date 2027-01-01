import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

ColumnLayout {
    id: root
    required property Bridge api
    readonly property var device: api.state.device
    spacing: 10

    DeviceDetails {
        api: root.api
        visible: !!root.device?.model
        enabled: visible
        Layout.fillWidth: true
    }
    K.Separator { Layout.fillWidth: true }

    component Reading: RowLayout {
        id: row
        required property string label
        required property string value
        property bool positive: false
        Layout.fillWidth: true
        spacing: 12
        QQC.Label {
            Layout.alignment: Qt.AlignTop
            Layout.maximumWidth: root.width * 0.56
            wrapMode: Text.Wrap
            text: row.label
            opacity: 0.8
            Accessible.ignored: true
        }
        QQC.Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignRight
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: row.value
            color: row.positive ? BatteryText.readable(K.Theme.positiveTextColor, K.Theme.backgroundColor, K.Theme.textColor) : K.Theme.textColor
            Accessible.name: row.label + " " + text
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 4
        QQC.Label {
            Layout.fillWidth: true
            Layout.bottomMargin: 2
            wrapMode: Text.Wrap
            font.bold: true
            text: root.api.translate("Live diagnostics")
        }
        Reading {
            label: root.api.translate("Control channel")
            value: root.api.translate(root.api.ready ? "Active" : "Inactive")
            positive: root.api.ready
        }
        Reading {
            label: root.api.translate("Battery readings")
            value: root.api.translate(root.device?.levels?.some(n => n != null) ? "Received" : "No readings yet")
        }
        Reading {
            visible: !positions.count
            label: root.api.translate("Wear sensor")
            value: root.api.translate(root.device?.worn != null ? "Detected" : "No readings yet")
        }
        Repeater {
            id: positions
            model: !root.api.headphones && root.device?.positions ? 2 : 0
            Reading {
                required property int index
                readonly property var labels: ({
                    inEar: "In ear", outOfEar: "Out of ear", inCase: "In case", disconnected: "Disconnected"
                })
                label: root.api.translate(index ? "Secondary AirPod" : "Primary AirPod")
                objectName: "earPosition" + index
                value: root.api.translate(labels[root.device?.positions?.[index]] ?? "No readings yet")
            }
        }
        Reading {
            label: root.api.translate("Audio output")
            value: !root.api.outputChoice.available ? root.api.translate("Unavailable")
                : root.api.state.codec || root.api.translate("Available")
        }
        Reading {
            label: root.api.translate("Default output")
            value: !root.api.outputChoice.available || root.api.state.default_output == null ? "—"
                : root.api.translate(root.api.outputChoice.isDefault ? "Yes" : "No")
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 5
        QQC.Label {
            id: report
            Accessible.ignored: true
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: root.api.translate("Report without names or serial numbers")
            opacity: 0.8
        }
        QQC.TextArea {
            id: command
            objectName: "reportCommand"
            Layout.fillWidth: true
            padding: 6
            background: Rectangle {
                radius: 5
                color: Qt.alpha(K.Theme.textColor, 0.055)
                border.width: command.visualFocus ? 2 : 0
                border.color: Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
            }
            font.family: "monospace"
            readOnly: true
            selectByMouse: true
            wrapMode: TextEdit.Wrap
            text: "plasmapods-cli diagnostics"
            Accessible.name: report.text
            readonly property bool visualFocus: activeFocus && (focusReason === Qt.TabFocusReason || focusReason === Qt.BacktabFocusReason)
            onVisualFocusChanged: if (visualFocus) selectAll()
        }
    }
    K.Separator { visible: forget.visible; Layout.fillWidth: true }
    ForgetPair {
        id: forget
        api: root.api
        pairId: root.api.current
        pairName: root.api.currentPairName
        visible: root.api.ready && !!pairId
    }
}
