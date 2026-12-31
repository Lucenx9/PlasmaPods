import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import org.kde.plasma.core as PlasmaCore

PlasmaCore.Dialog {
    id: popup
    required property Bridge api
    required property var containment
    readonly property rect workArea: {
        const screen = containment?.screenGeometry
        if (!screen || screen.width <= 0 || screen.height <= 0)
            return Qt.rect(Screen.virtualX, Screen.virtualY, Screen.width, Screen.height)
        // Plasma reports the usable area relative to the widget's screen.
        const area = containment.availableScreenRect
        if (area.width <= 0 || area.height <= 0) return screen
        return Qt.rect(screen.x + area.x, screen.y + area.y, area.width, area.height)
    }
    readonly property var readings: api.nearbyReadings
    property var previous
    property string pairId: ""
    readonly property var sample: connected ? api.state.device : readings?.[pairId]
    // The same card follows an opened case through to the connection.
    property bool connected: false
    // Until the first report, Max and earbuds look the same.
    readonly property bool shapeKnown: !connected || api.batteryCount > 0
    readonly property var state: api.state
    property var previousState
    signal announced(string text)
    onAnnounced: text => card.Accessible.announce?.(text)
    // KWin places OSDs itself. A notification surface accepts our position.
    type: PlasmaCore.Dialog.Notification
    backgroundHints: PlasmaCore.Dialog.NoBackground
    flags: Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus | Qt.WindowTransparentForInput
    // The card already has a transparent margin inside the window.
    readonly property int inset: 24 - card.anchors.margins
    x: workArea.x + Math.max(0, workArea.width - width - inset)
    y: workArea.y + Math.max(0, workArea.height - height - inset)
    visible: false

    onReadingsChanged: {
        const last = previous
        previous = readings
        if (!connected && pairId && !readings?.[pairId]?.openedAt) dismiss()
        // A newly loaded widget must not replay the service's last event.
        if (!last || !readings) return
        for (const id of Object.keys(readings)) {
            const opened = readings[id].openedAt
            const age = Date.now() - opened
            if (opened && opened !== last[id]?.openedAt && age >= 0 && age < 3000) {
                reveal(id, false)
                return
            }
        }
    }
    onStateChanged: {
        const last = previousState
        previousState = state
        const canShow = state.status === "ready" && state.popup !== false
        // A long poll can skip a disconnect or a restart between two ready sessions.
        const same = canShow && state.current === pairId && state.sessionRevision === last?.sessionRevision &&
            (state.revision ?? 0) >= (last?.revision ?? 0)
        if (connected && !same) dismiss()
        // A newly loaded widget leaves an earlier connection to the service's own notification.
        if (!last?.status || !canShow || !state.connectedAt || state.connectedAt === last.connectedAt) return
        const age = Date.now() - state.connectedAt
        if (age < 0 || age >= 1000) return
        reveal(state.current, true)
        // Qt 6.8 and later. Screen readers cannot find a card that never takes focus.
        // Let Bridge update currentPairName and language bindings before announcing.
        const at = state.connectedAt
        const id = state.current
        const session = state.sessionRevision
        Qt.callLater(() => {
            if (popup.visible && popup.connected && popup.pairId === id &&
                api.state.connectedAt === at && api.state.sessionRevision === session)
                announced(api.currentPairName + ", " + api.translate("Connected"))
        })
        // Without this answer, the service sends its notification instead.
        api.call("SetFor", [state.current, "connectionShown", String(state.connectedAt)], () => {})
    }
    function dismiss() {
        animation.stop()
        visible = false
        pairId = ""
        connected = false
    }
    function reveal(id, connection) {
        if (!visible) {
            card.opacity = 0
            card.scale = 0.94
            artwork.opening = 0
        }
        pairId = id
        connected = connection
        visible = true
        animation.restart()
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
                    text: popup.connected ? popup.api.currentPairName :
                        popup.api.pairName(popup.api.state.pairs?.findIndex(p => p.id === popup.pairId) ?? -1)
                    textFormat: Text.PlainText
                    font.bold: true
                    font.pixelSize: 17
                    elide: Text.ElideMiddle
                }
                QQC.Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: popup.api.translate(popup.connected ? "Connected" : "Case open")
                    font.pixelSize: 12
                    opacity: 0.8
                }
                OpenCase { id: artwork; visible: !popup.connected; Layout.alignment: Qt.AlignHCenter }
                RowLayout {
                    visible: popup.connected
                    opacity: popup.shapeKnown ? 1 : 0
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredHeight: artwork.implicitHeight
                    spacing: 12
                    Repeater {
                        model: popup.api.headphones ? 1 : 2
                        Image {
                            required property int index
                            Layout.preferredWidth: popup.api.headphones ? 96 : 60
                            Layout.preferredHeight: popup.api.headphones ? 96 : 80
                            sourceSize.height: 2 * Layout.preferredHeight
                            fillMode: Image.PreserveAspectFit
                            mirror: index === 1
                            source: popup.api.earpiece
                        }
                    }
                }
                NearbyLevels {
                    api: popup.api
                    reading: popup.sample
                    opacity: popup.shapeKnown ? 1 : 0
                    single: popup.connected && popup.api.headphones
                    Layout.fillWidth: true
                }
            }
        }
        SequentialAnimation {
            id: animation
            ParallelAnimation {
                NumberAnimation { target: card; property: "opacity"; to: 1; duration: K.Units.shortDuration }
                NumberAnimation { target: card; property: "scale"; to: 1; duration: K.Units.longDuration; easing.type: Easing.OutCubic }
                NumberAnimation { target: artwork; property: "opening"; to: 1; duration: 2 * K.Units.longDuration; easing.type: Easing.OutCubic }
            }
            PauseAnimation { duration: 4000 }
            NumberAnimation { target: card; property: "opacity"; to: 0; duration: K.Units.shortDuration }
            ScriptAction { script: popup.dismiss() }
        }
    }
}
