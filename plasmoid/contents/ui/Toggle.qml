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
    signal change(bool value)
    Layout.fillWidth: true
    implicitHeight: Math.max(44, implicitContentHeight + topPadding + bottomPadding)
    Accessible.role: Accessible.CheckBox
    Accessible.checked: enabledValue
    Accessible.description: known ? "" : root.api.translate("Status unavailable")
    onClicked: known ? change(!enabledValue) : options.popup()
    QQC.Menu {
        id: options
        QQC.MenuItem { text: root.api.translate("Enable"); onTriggered: root.change(true) }
        QQC.MenuItem { text: root.api.translate("Disable"); onTriggered: root.change(false) }
    }
    background: Rectangle {
        color: Qt.alpha(K.Theme.textColor,root.down ? 0.12 : root.hovered ? 0.07 : 0)
        radius: 6
        border.color: root.visualFocus ? K.Theme.highlightColor : "transparent"
    }
    contentItem: RowLayout {
        spacing: 10
        K.Icon { source: root.symbol; isMask: true; color: K.Theme.textColor; implicitWidth: 19; implicitHeight: 19 }
        QQC.Label { text: root.text; Layout.fillWidth: true; wrapMode: Text.Wrap }
        QQC.Label { visible: !root.known; text: "—"; horizontalAlignment: Text.AlignHCenter; Layout.preferredWidth: 36 }
        Rectangle {
            visible: root.known
            implicitWidth: 36
            implicitHeight: 21
            radius: 11
            color: root.enabledValue ? K.Theme.highlightColor : Qt.alpha(K.Theme.textColor,0.28)
            Rectangle {
                width: 15; height: 15; radius: 8; y: 3
                x: root.enabledValue ? 18 : 3
                color: "white"
                Behavior on x { NumberAnimation { duration: K.Units.shortDuration; easing.type: Easing.OutCubic } }
            }
        }
    }
}
