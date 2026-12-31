import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

QQC.AbstractButton {
    id: root
    required property Bridge api
    required property string symbol
    required property bool enabledValue
    property string explanation: ""
    signal change(bool value)
    Layout.fillWidth: true
    leftPadding: 6
    rightPadding: 6
    topPadding: 4
    bottomPadding: 4
    implicitHeight: Math.max(44, implicitContentHeight + topPadding + bottomPadding)
    Accessible.role: Accessible.CheckBox
    // Qt copies the native checked state when accessibility starts.
    checked: enabledValue
    Accessible.checked: checked
    Accessible.onToggleAction: if (root.visible && root.enabled) root.clicked()
    Accessible.description: explanation
    // A press started on the old value would send the wrong choice.
    PairPressGuard { api: root.api; button: root; target: String(root.enabledValue) }
    onClicked: change(!enabledValue)
    background: Rectangle {
        color: Qt.alpha(K.Theme.highlightColor, root.down ? 0.28 : root.hovered ? 0.13 : 0)
        radius: 6
        border.width: root.visualFocus ? 2 : 0
        border.color: Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
    }
    contentItem: RowLayout {
        spacing: 10
        SymbolIcon { symbol: root.symbol; size: 22; color: K.Theme.textColor; Accessible.ignored: true }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 1
            QQC.Label {
                objectName: "toggleTitle"
                text: root.text
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: root.enabled ? K.Theme.textColor : Qt.alpha(root.K.Theme.textColor, 0.68)
            }
            QQC.Label {
                visible: !!root.explanation
                text: root.explanation
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: root.enabled ? K.Theme.textColor : Qt.alpha(root.K.Theme.textColor, 0.68)
                opacity: 0.8
            }
        }
        Rectangle {
            K.Theme.inherit: false
            K.Theme.colorSet: K.Theme.Button
            opacity: root.enabled ? 1 : 0.55
            implicitWidth: 36
            implicitHeight: 22
            radius: 11
            color: root.enabledValue ? K.Theme.highlightColor : Qt.alpha(root.K.Theme.textColor, 0.12)
            border.width: root.enabledValue ? 0 : 1
            border.color: Qt.alpha(root.K.Theme.textColor, 0.55)
            Behavior on color {
                enabled: knob.animated
                ColorAnimation { duration: K.Units.shortDuration; easing.type: Easing.OutCubic }
            }
            Rectangle {
                id: knob
                readonly property bool animated: root.visible && !root.visualFocus && K.Units.shortDuration > 0
                width: 16; height: 16; radius: 8; y: 3
                x: root.enabledValue ? parent.width - width - 3 : 3
                color: !root.enabledValue ? Qt.alpha(root.K.Theme.textColor, 0.75)
                       : BatteryText.luminance(K.Theme.highlightColor) > 0.18 ? Qt.alpha("black", 0.8) : "white"
                Behavior on x {
                    enabled: knob.animated
                    NumberAnimation { duration: K.Units.shortDuration; easing.type: Easing.OutCubic }
                }
            }
        }
    }
}
