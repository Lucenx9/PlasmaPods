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
    spacing: compact ? 0 : 3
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
            property int level: root.level ?? -1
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
    GridLayout {
        Layout.alignment: Qt.AlignHCenter
        Layout.fillWidth: root.compact
        Layout.fillHeight: false
        // Stack the bar under its label only when the batteries are side by side.
        columns: width < 2 * caption.Layout.preferredWidth ? 1 : 2
        columnSpacing: 12
        rowSpacing: 0
        Row {
            id: caption
            visible: root.compact
            Layout.fillWidth: parent.columns === 1
            Layout.preferredWidth: Math.max(part.font.pixelSize * 6, Math.ceil(part.implicitWidth) + spacing + bolt.size)
            spacing: 3
            QQC.Label {
                id: part
                width: Math.min(Math.ceil(implicitWidth), Math.max(0, caption.width - caption.spacing - bolt.size))
                text: root.title
                wrapMode: Text.Wrap
                opacity: 0.85
            }
        }
        RowLayout {
            id: readout
            Layout.fillWidth: root.compact
            spacing: root.compact ? 6 : 3
            LevelBar {
                visible: root.compact
                Layout.fillWidth: true
                level: root.level
            }
            // Balance the bolt so the reading stays centered under its ring.
            Item { visible: root.charging && !root.compact; implicitWidth: bolt.implicitWidth }
            QQC.Label {
                id: percentage
                objectName: "reading"
                Layout.minimumWidth: root.compact ? Math.ceil(widest.advanceWidth) : implicitWidth
                horizontalAlignment: root.compact ? Text.AlignRight : Text.AlignLeft
                text: root.level === null ? "—" : root.level + "%"
                font.bold: !root.compact
                font.pixelSize: root.compact ? part.font.pixelSize : 16
                TextMetrics { id: widest; font: percentage.font; text: "100%" }
            }
            SymbolIcon {
                id: bolt
                objectName: "chargingBolt"
                parent: root.compact ? caption : readout
                anchors.verticalCenter: parent === caption ? parent.verticalCenter : undefined
                visible: root.charging
                symbol: Qt.resolvedUrl("../images/bolt.svg")
                size: root.compact ? 14 : 16
                color: BatteryText.readable(root.ink, K.Theme.backgroundColor, K.Theme.textColor)
                Accessible.name: root.api.translate("Charging")
            }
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
        Layout.fillWidth: root.compact
        wrapMode: Text.Wrap
        Layout.alignment: root.compact ? Qt.AlignLeft : Qt.AlignHCenter
    }
}
