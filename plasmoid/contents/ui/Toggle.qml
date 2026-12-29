import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

QQC.AbstractButton {
    id: root
    required property Bridge api
    required property string symbol
    required property bool enabledValue
    property bool known: true
    property bool fallback: api.isDefault(objectName)
    readonly property bool asksChoice: !known || fallback
    property string explanation: ""
    readonly property alias titleLabel: titleLabel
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
    Accessible.description: known ? explanation : root.api.translate("Status unavailable")
    Connections {
        target: root.api
        function onPickerSessionChanged() { options.close() }
    }
    onVisibleChanged: if (!visible) options.close()
    // A press started on the old value or menu action would send the wrong choice.
    PairPressGuard { api: root.api; button: root; target: root.asksChoice ? "menu" : String(root.enabledValue) }
    onClicked: {
        if (!asksChoice) return change(!enabledValue)
        options.returnReason = focusReason
        options.open()
    }
    QQC.Menu {
        id: options
        onAboutToShow: contentItem.enabled = true
        onAboutToHide: contentItem.enabled = false
        objectName: "toggleOptions"
        property int returnReason: Qt.PopupFocusReason
        x: root.width - width
        y: root.height
        margins: K.Units.smallSpacing
        onClosed: {
            if (!root.visible) return
            root.forceActiveFocus(returnReason)
            // The popup may already have restored focus with a non-keyboard reason.
            root.focusReason = returnReason
        }
        SettingsMenuItem { text: root.api.translate("Enable"); onTriggered: root.change(true) }
        SettingsMenuItem { text: root.api.translate("Disable"); onTriggered: root.change(false) }
    }
    background: Rectangle {
        color: Qt.alpha(K.Theme.highlightColor, root.down ? 0.28 : root.hovered ? 0.13 : 0)
        radius: 6
        border.width: root.visualFocus ? 2 : 0
        border.color: Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
    }
    contentItem: RowLayout {
        spacing: 10
        SymbolIcon { symbol: root.symbol; size: 22; color: K.Theme.textColor }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 1
            QQC.Label {
                id: titleLabel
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
        QQC.Label { visible: !root.known; text: "—"; horizontalAlignment: Text.AlignHCenter; Layout.preferredWidth: 36 }
        Rectangle {
            visible: root.known
            opacity: root.enabled ? 1 : 0.55
            implicitWidth: 36
            implicitHeight: 21
            radius: 11
            color: root.enabledValue ? K.Theme.highlightColor : Qt.alpha(K.Theme.textColor,0.28)
            Behavior on color {
                enabled: knob.animated
                ColorAnimation { duration: K.Units.shortDuration; easing.type: Easing.OutCubic }
            }
            Rectangle {
                id: knob
                readonly property bool animated: root.visible && !root.visualFocus && K.Units.shortDuration > 0
                width: 15; height: 15; radius: 8; y: 3
                x: root.enabledValue ? 18 : 3
                color: "white"
                Behavior on x {
                    enabled: knob.animated
                    NumberAnimation { duration: K.Units.shortDuration; easing.type: Easing.OutCubic }
                }
            }
        }
    }
}
