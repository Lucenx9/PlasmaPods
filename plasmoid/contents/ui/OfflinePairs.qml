import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

ColumnLayout {
    id: list
    required property Bridge api
    property var pending: null
    spacing: 4

    function connectPair(command, id) {
        const request = {id}
        pending = request
        api.send(command, command === "select" ? id : 1, (ok, published) => {
            if (pending !== request) return
            // Wait can still be showing the list from before the connection.
            pending = ok && published > api.revision ? {id, revision: published} : null
        })
    }
    Connections {
        target: list.api
        function onRevisionChanged() {
            if (list.pending?.revision && list.api.revision >= list.pending.revision) list.pending = null
        }
        function onPickerSessionChanged() { list.pending = null }
        function onCurrentChanged() { list.pending = null }
    }

    Repeater {
        // Keep focus on the same row across battery updates.
        model: list.visible ? (list.api.state.pairs?.length ?? 0) : 0
        ColumnLayout {
            id: row
            required property int index
            objectName: "offlinePair" + index
            Layout.fillWidth: true
            spacing: 4
            readonly property var pair: list.api.state.pairs?.[index]
            readonly property string pairId: pair?.id ?? ""
            readonly property string pairName: list.api.pairName(index)
            readonly property bool proximity: list.api.state.nearby_ids?.includes(pairId) ?? false
            readonly property var sample: list.api.state.nearby?.[pairId]
            readonly property bool current: list.api.current === pairId
            readonly property bool canForget: !list.api.current || current
            readonly property string command: current && list.api.state.status === "unavailable" ? "refresh" :
                current && list.api.state.status === "offline" ? "connect" : "select"
            readonly property string target: JSON.stringify([pairId, pair?.connected, list.api.current, command])
            readonly property string menuTarget: JSON.stringify([target, proximity, list.api.pickerSession])
            onMenuTargetChanged: options.close()

            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                CommandButton {
                    id: connect
                    objectName: "connectPair"
                    api: list.api
                    target: row.target
                    Layout.fillWidth: true
                    implicitHeight: Math.max(48, implicitContentHeight + 12)
                    enabled: visible && !!row.pairId && !list.pending
                    readonly property bool busy: list.pending?.id === row.pairId
                    Accessible.name: actionLabel.text + " · " + row.pairName
                    Accessible.description: detail.text
                    Accessible.onPressAction: if (visible && enabled) clicked()
                    QQC.ToolTip.text: Accessible.name
                    QQC.ToolTip.visible: enabled && nameLabel.truncated && (hovered || visualFocus)
                    QQC.ToolTip.delay: K.Units.toolTipDelay
                    onClicked: list.connectPair(row.command, row.pairId)
                    padding: 6
                    background: Rectangle {
                        radius: 5
                        color: Qt.alpha(K.Theme.highlightColor, connect.down ? 0.28 :
                            options.visible ? 0.22 : connect.hovered ? 0.13 : 0)
                        border.width: connect.visualFocus ? 2 : 0
                        border.color: Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
                    }
                    contentItem: RowLayout {
                        spacing: 12
                        opacity: connect.enabled || connect.busy ? 1 : 0.65
                        SymbolIcon {
                            symbol: Qt.resolvedUrl("../images/coppia.svg")
                            size: 24
                            color: list.K.Theme.textColor
                            Accessible.ignored: true
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            QQC.Label {
                                id: nameLabel
                                objectName: "pairName"
                                Layout.fillWidth: true
                                color: list.K.Theme.textColor
                                text: row.pairName
                                textFormat: Text.PlainText
                                elide: Text.ElideMiddle
                                Accessible.ignored: true
                            }
                            QQC.Label {
                                id: detail
                                Layout.fillWidth: true
                                visible: !!text
                                text: row.sample ? list.api.nearbyTime(row.sample) :
                                    row.pair?.connected ? list.api.translate("Connected") : ""
                                color: list.K.Theme.textColor
                                font.pointSize: list.K.Theme.smallFont.pointSize
                                opacity: 0.8
                                wrapMode: Text.Wrap
                                Accessible.ignored: true
                            }
                        }
                        QQC.Label {
                            id: actionLabel
                            objectName: "pairAction"
                            text: list.api.translate(connect.busy ? "Connecting…" :
                                row.command === "refresh" ? "Retry" : row.pair?.connected ? "Select" : "Connect")
                            color: BatteryText.readable(list.K.Theme.linkColor,
                                Qt.tint(list.K.Theme.backgroundColor, connect.background.color), list.K.Theme.textColor)
                            Accessible.ignored: true
                        }
                    }
                }
                QQC.ToolButton {
                    id: more
                    objectName: "pairOptions"
                    PairPressGuard { api: list.api; button: more; target: row.menuTarget }
                    visible: row.canForget || row.proximity
                    enabled: visible
                    Layout.minimumWidth: 40
                    Layout.minimumHeight: 40
                    icon.name: "overflow-menu"
                    highlighted: options.visible
                    Accessible.role: Accessible.ButtonMenu
                    Accessible.name: list.api.translate("Pair options") + " · " + row.pairName
                    Accessible.onPressAction: if (visible && enabled) clicked()
                    QQC.ToolTip.text: Accessible.name
                    QQC.ToolTip.visible: !options.visible && (hovered || visualFocus)
                    QQC.ToolTip.delay: K.Units.toolTipDelay
                    onClicked: {
                        options.returnReason = focusReason
                        // The menu only knows its full height after opening. Choose the roomier side.
                        options.above = mapToItem(null, 0, height / 2).y > Window.window.height / 2
                        options.open()
                    }
                    QQC.Menu {
                        id: options
                        objectName: "pairMenu"
                        property int returnReason: Qt.PopupFocusReason
                        property bool above: false
                        x: more.width - width
                        y: above ? -height - margins : more.height + margins
                        margins: K.Units.smallSpacing
                        onAboutToShow: contentItem.enabled = true
                        onAboutToHide: contentItem.enabled = false
                        function restoreFocus() {
                            if (!more.visible || forget.confirming) return
                            more.forceActiveFocus(returnReason)
                            more.focusReason = returnReason
                        }
                        onClosed: restoreFocus()
                        SettingsMenuItem {
                            objectName: "disableProximity"
                            visible: row.proximity
                            enabled: visible
                            height: visible ? implicitHeight : 0
                            text: list.api.translate("Disable proximity")
                            icon.name: "network-bluetooth"
                            Accessible.name: text + " · " + row.pairName
                            onTriggered: list.api.send("forget", row.pairId)
                        }
                        SettingsMenuItem {
                            objectName: "forgetPairAction"
                            visible: row.canForget
                            enabled: visible && forget.removal !== "pending"
                            height: visible ? implicitHeight : 0
                            text: list.api.translate("Forget pair…")
                            icon.name: "edit-delete"
                            Accessible.name: text + " · " + row.pairName
                            onTriggered: forget.ask()
                        }
                    }
                }
            }
            Loader {
                active: !!row.sample
                visible: active
                Layout.fillWidth: true
                Layout.bottomMargin: 8
                sourceComponent: NearbyLevels { api: list.api; reading: row.sample }
            }
            ForgetPair {
                id: forget
                // An empty layout would otherwise keep the height of a cleared wallet warning.
                Layout.preferredHeight: implicitHeight
                api: list.api
                pairId: row.pairId
                pairName: row.pairName
                showButton: false
                onConfirmingChanged: if (!confirming) options.restoreFocus()
                visible: row.canForget
                enabled: visible
            }
        }
    }
}
