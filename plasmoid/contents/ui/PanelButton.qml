import QtQuick
import QtQuick.Controls as QQC
import "batterytext.js" as BatteryText
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

QQC.AbstractButton {
    id: button
    required property bool vertical
    property bool capturing: false
    property string micSymbol: "audio-input-microphone"
    property int level: -1

    implicitWidth: 32
    implicitHeight: implicitWidth
    Layout.fillWidth: vertical
    Layout.fillHeight: !vertical
    Layout.minimumWidth: vertical ? 0 : implicitWidth
    Layout.maximumWidth: vertical ? Infinity : implicitWidth
    Layout.minimumHeight: vertical ? implicitHeight : 0
    Layout.maximumHeight: vertical ? implicitHeight : Infinity

    activeFocusOnTab: true
    Accessible.role: Accessible.Button
    Accessible.onPressAction: if (enabled) clicked()
    function isRepeat(event) { return event.isAutoRepeat }
    function dropRepeat(event) { if (event.key === Qt.Key_Space && isRepeat(event)) event.accepted = true }
    Keys.onReturnPressed: event => { if (!isRepeat(event)) clicked() }
    Keys.onEnterPressed: event => { if (!isRepeat(event)) clicked() }
    // Qt Quick clicks a button each time a held Space repeats.
    Keys.onPressed: event => dropRepeat(event)
    Keys.onReleased: event => dropRepeat(event)
    background: Rectangle {
        color: "transparent"
        radius: 4
        border.width: button.visualFocus ? 2 : 0
        border.color: Qt.tint(Kirigami.Theme.textColor, Qt.alpha(Kirigami.Theme.highlightColor, 0.65))
    }

    Text {
        id: percentage
        objectName: "batteryPercentage"
        visible: !button.capturing && button.level >= 0
        anchors.fill: parent
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        FontMetrics {
            id: minimumFont
            font.pixelSize: percentage.minimumPixelSize
            font.weight: percentage.font.weight
        }
        readonly property string reading: button.level + "%"
        text: button.vertical && minimumFont.advanceWidth(reading) > width
              ? button.level + "\n%" : reading
        font.pixelSize: 12
        font.weight: Font.DemiBold
        fontSizeMode: Text.Fit
        minimumPixelSize: 7
        color: button.level < 20
               ? BatteryText.readable(Kirigami.Theme.neutralTextColor, Kirigami.Theme.backgroundColor, Kirigami.Theme.textColor)
               : Kirigami.Theme.textColor
    }
    Kirigami.Icon {
        objectName: "coppia"
        visible: button.capturing || button.level < 0
        anchors.centerIn: parent
        width: Math.min(22, parent.width, parent.height)
        height: width
        isMask: true
        color: button.capturing ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
        source: button.capturing ? button.micSymbol : Qt.resolvedUrl("../images/coppia.svg")
    }
}
