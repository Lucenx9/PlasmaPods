import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import org.kde.plasma.core as PlasmaCore

PlasmaCore.Dialog {
    id: popup
    required property Bridge api
    readonly property var readings: api.state.nearby
    property var previous
    property string pairId: ""
    readonly property var sample: readings?.[pairId]
    type: PlasmaCore.Dialog.OnScreenDisplay
    backgroundHints: PlasmaCore.Dialog.NoBackground
    outputOnly: true
    flags: Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus | Qt.WindowStaysOnTopHint
    visible: false

    onReadingsChanged: {
        const last = previous
        previous = readings
        if (pairId && !readings?.[pairId]?.openedAt) {
            reveal.stop()
            visible = false
            pairId = ""
        }
        // A newly loaded widget must not replay the service's last event.
        if (!last || !readings) return
        for (const id of Object.keys(readings)) {
            const opened = readings[id].openedAt
            const age = Date.now() - opened
            if (opened && opened !== last[id]?.openedAt && age >= 0 && age < 3000) {
                pairId = id
                visible = true
                reveal.restart()
                return
            }
        }
    }
    mainItem: Item {
        width: 316
        height: content.implicitHeight + 44
        Rectangle {
            id: card
            anchors.fill: parent
            anchors.margins: 4
            radius: 26
            color: K.Theme.backgroundColor
            border.color: Qt.alpha(K.Theme.textColor, 0.17)
            ColumnLayout {
                id: content
                anchors.centerIn: parent
                width: parent.width - 44
                spacing: 7
                QQC.Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: popup.api.pairName(popup.api.state.pairs?.findIndex(p => p.id === popup.pairId) ?? -1)
                    textFormat: Text.PlainText
                    font.bold: true
                    font.pixelSize: 17
                    elide: Text.ElideMiddle
                }
                QQC.Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: popup.api.translate("Case open")
                    font.pixelSize: 12
                    opacity: 0.8
                }
                OpenCase { id: artwork; Layout.alignment: Qt.AlignHCenter }
                NearbyLevels { api: popup.api; reading: popup.sample; Layout.fillWidth: true }
            }
        }
        SequentialAnimation {
            id: reveal
            ParallelAnimation {
                NumberAnimation { target: card; property: "opacity"; from: 0; to: 1; duration: K.Units.shortDuration }
                NumberAnimation { target: card; property: "scale"; from: 0.94; to: 1; duration: K.Units.longDuration; easing.type: Easing.OutCubic }
                NumberAnimation { target: artwork; property: "opening"; from: 0; to: 1; duration: 2 * K.Units.longDuration; easing.type: Easing.OutCubic }
            }
            PauseAnimation { duration: 4000 }
            NumberAnimation { target: card; property: "opacity"; to: 0; duration: K.Units.shortDuration }
            ScriptAction { script: popup.visible = false }
        }
    }
}
