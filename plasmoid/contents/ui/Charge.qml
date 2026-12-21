import QtQuick
import "batterytext.js" as BatteryText
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    required property int slot
    required property var device
    property bool compact: false
    readonly property int ringSize: 76
    readonly property real extraRingSpace: Math.max(0, Math.min(width - 10, 124) - ringSize)
    readonly property var level: device?.levels?.[slot] ?? null
    readonly property bool charging: level !== null && !!device?.charging?.[slot]
    readonly property bool optimized: level !== null && !!device?.optimized?.[slot]
    readonly property color ink: level !== null && level < 20 ? K.Theme.neutralTextColor : K.Theme.positiveTextColor
    readonly property string title: api.headphones ? api.translate("Headphones") : [root.api.translate("Left"), root.api.translate("Right"), root.api.translate("Case")][slot]
    spacing: 3
    Item {
        visible: !root.compact
        Layout.fillHeight: true
        Layout.fillWidth: true
        Layout.preferredHeight: root.ringSize
        Layout.preferredWidth: root.ringSize
        Layout.alignment: Qt.AlignHCenter
        Image {
            objectName: root.compact ? "" : "art" + root.slot
            anchors.centerIn: parent
            width: root.api.headphones || root.slot === 2 ? height : Math.round(height * 0.75)
            height: Math.round(ring.width * 48 / root.ringSize)
            sourceSize: Qt.size(width * 2, height * 2)
            fillMode: Image.PreserveAspectFit
            mirror: root.slot === 1
            source: root.slot === 2 ? root.api.chargingCase : root.api.earpiece
        }
        Canvas {
            id: ring
            anchors.centerIn: parent
            width: Math.min(parent.width, parent.height)
            height: width
            onWidthChanged: requestPaint()
            property color ink: root.ink
            property color track: Qt.alpha(K.Theme.textColor, 0.13)
            property var level: root.level
            onInkChanged: requestPaint()
            onLevelChanged: requestPaint()
            onTrackChanged: requestPaint()
            onPaint: {
                const c = getContext("2d")
                c.clearRect(0,0,width,height)
                const center = width / 2
                c.lineWidth = 4
                c.lineCap = "round"
                c.strokeStyle = track
                c.beginPath()
                c.arc(center,center,center - 3,0,Math.PI*2)
                c.stroke()
                if (level > 0) {
                    c.strokeStyle = ink
                    c.beginPath()
                    c.arc(center,center,center - 3,-Math.PI/2,Math.PI*(level/50 - 0.5))
                    c.stroke()
                }
            }
        }
    }
    RowLayout {
        Layout.alignment: Qt.AlignHCenter
        Layout.fillWidth: root.compact
        Layout.fillHeight: false
        spacing: 3
        QQC.Label { id: part; visible: root.compact; Layout.fillWidth: true; text: root.title; wrapMode: Text.Wrap }
        RowLayout {
            layoutDirection: root.compact ? Qt.RightToLeft : Qt.LeftToRight
            spacing: 3
            // Balance the bolt so the reading stays centered under its ring.
            Item { visible: root.charging && !root.compact; implicitWidth: bolt.implicitWidth }
            QQC.Label {
                objectName: "reading"
                text: root.level === null ? "—" : root.level + "%"
                font.bold: !root.compact
                font.pixelSize: root.compact ? part.font.pixelSize : 16
            }
            SymbolIcon {
                id: bolt
                visible: root.charging
                symbol: !root.compact ? Qt.resolvedUrl("../images/bolt.svg") :
                    root.level < 20 ? "battery-low-charging-symbolic" : "battery-good-charging-symbolic"
                size: 16
                color: root.ink
                Accessible.name: root.api.translate("Charging")
            }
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
    QQC.Label {
        id: status
        objectName: "optimizedStatus"
        // Keep the ring columns aligned when only one AirPod reports optimized charging.
        visible: root.compact ? root.optimized :
            !!root.device?.optimized?.some((on, index) => on && root.device.levels?.[index] != null)
        text: root.optimized ? root.api.translate("Optimized") : ""
        color: BatteryText.readable(root.ink, K.Theme.backgroundColor, K.Theme.textColor)
        font.pixelSize: root.compact ? part.font.pixelSize : 12
        Layout.alignment: root.compact ? Qt.AlignLeft : Qt.AlignHCenter
    }
}
