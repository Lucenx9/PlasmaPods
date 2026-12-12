import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    required property int slot
    required property var device
    property bool compact: false
    readonly property var level: device?.levels[slot] ?? null
    readonly property bool charging: device?.charging[slot] ?? false
    readonly property color ink: level !== null && level < 20 ? K.Theme.neutralTextColor : K.Theme.positiveTextColor
    readonly property string title: api.headphones ? api.translate("Headphones") : [root.api.translate("Left"), root.api.translate("Right"), root.api.translate("Case")][slot]
    spacing: 3
    Item {
        visible: !root.compact
        Layout.preferredHeight: 76
        Layout.preferredWidth: 76
        Layout.alignment: Qt.AlignHCenter
        Image {
            anchors.centerIn: parent
            width: root.api.headphones || root.slot === 2 ? 48 : 36
            height: 48
            fillMode: Image.PreserveAspectFit
            mirror: root.slot === 1
            source: root.api.headphones ? "../images/max.svg" : root.slot === 2 ? "../images/case.svg" : "../images/bud.svg"
        }
        Canvas {
            id: ring
            anchors.fill: parent
            property color ink: root.ink
            property color track: Qt.alpha(K.Theme.textColor, 0.13)
            property var level: root.level
            onInkChanged: requestPaint()
            onLevelChanged: requestPaint()
            onTrackChanged: requestPaint()
            onPaint: {
                const c = getContext("2d")
                c.clearRect(0,0,width,height)
                c.lineWidth = 4
                c.lineCap = "round"
                c.strokeStyle = track
                c.beginPath()
                c.arc(38,38,35,0,Math.PI*2)
                c.stroke()
                if (level > 0) {
                    c.strokeStyle = ink
                    c.beginPath()
                    c.arc(38,38,35,-Math.PI/2,Math.PI*(level/50 - 0.5))
                    c.stroke()
                }
            }
        }
    }
    RowLayout {
        Layout.alignment: Qt.AlignHCenter
        Layout.fillWidth: root.compact
        spacing: 3
        QQC.Label { visible: root.compact; Layout.fillWidth: true; text: root.title }
        QQC.Label {
            text: root.level === null ? "—" : root.level + "%"
            font.bold: !root.compact
            font.pixelSize: root.compact ? 13 : 16
        }
        K.Icon {
            visible: root.charging
            source: Qt.resolvedUrl("../images/bolt.svg")
            isMask: true
            color: root.ink
            implicitWidth: 16
            implicitHeight: 16
            Accessible.name: root.api.translate("Charging")
        }
    }
    Rectangle {
        visible: root.compact
        Layout.fillWidth: true
        implicitHeight: 4
        radius: 2
        color: Qt.alpha(K.Theme.textColor, 0.13)
        Rectangle {
            height: parent.height
            width: parent.width * (root.level ?? 0) / 100
            radius: 2
            color: root.ink
        }
    }
    QQC.Label { visible: !root.compact; text: root.title; Layout.alignment: Qt.AlignHCenter; opacity: 0.82; font.pixelSize: 12 }
}
