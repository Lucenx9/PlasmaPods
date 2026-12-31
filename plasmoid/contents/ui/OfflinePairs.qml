pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

ColumnLayout {
    id: list
    required property Bridge api
    required property int pairCount
    property var pending: null
    visible: pairCount > 0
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

    // Keep rows across a trip to Updates. If the count changes while hidden,
    // release the old rows and wait until the list is shown to build new ones.
    onPairCountChanged: rows.model = visible ? pairCount : 0
    onVisibleChanged: {
        if (visible) rows.model = pairCount
        // With Qt 6.8.2, keeping 14 rows cost 7.7 MiB and 15 cost 8.2 MiB.
        else if (pairCount > 14) rows.model = 0
    }
    Repeater {
        id: rows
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
            readonly property var sample: list.api.nearbyReadings?.[pairId]
            readonly property bool current: list.api.current === pairId
            readonly property bool canForget: !list.api.current || current
            readonly property string command: current && list.api.state.status === "unavailable" ? "refresh" :
                current && list.api.state.status === "offline" ? "connect" : "select"
            readonly property string target: JSON.stringify([pairId, pair?.connected, list.api.current, command])
            readonly property string menuTarget: JSON.stringify([target, proximity, list.api.pickerSession])
            onMenuTargetChanged: options.close()
            onVisibleChanged: if (!visible) options.close()

            RowLayout {
                id: actions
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
                    leftPadding: 6
                    rightPadding: 6
                    background: Rectangle {
                        id: connectBackground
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
                            // Reserve the menu column without shrinking the clickable row.
                            Layout.rightMargin: more.visible ? 0 : more.Layout.minimumWidth + actions.spacing
                            text: list.api.translate(connect.busy ? "Connecting…" :
                                row.command === "refresh" ? "Retry" : row.pair?.connected ? "Select" : "Connect")
                            color: BatteryText.readable(list.K.Theme.linkColor,
                                Qt.tint(list.K.Theme.backgroundColor, connectBackground.color), list.K.Theme.textColor)
                            Accessible.ignored: true
                        }
                    }
                }
                IconButton {
                    id: more
                    objectName: "pairOptions"
                    PairPressGuard { api: list.api; button: more; target: row.menuTarget }
                    visible: row.canForget || row.proximity
                    enabled: visible
                    Layout.minimumWidth: 40
                    Layout.minimumHeight: 40
                    icon.source: "../images/more.svg"
                    highlighted: options.visible
                    Accessible.role: Accessible.ButtonMenu
                    Accessible.name: list.api.translate("Pair options") + " · " + row.pairName
                    Accessible.onPressAction: if (visible && enabled) clicked()
                    QQC.ToolTip.text: Accessible.name
                    QQC.ToolTip.visible: !options.visible && (hovered || visualFocus)
                    QQC.ToolTip.delay: K.Units.toolTipDelay
                    onClicked: options.showMenu()
                    SettingsMenu {
                        id: options
                        trigger: more
                        objectName: "pairMenu"
                        returnFocus: !forget.view?.confirming
                        SettingsMenuItem {
                            objectName: "disableProximity"
                            visible: row.proximity
                            enabled: visible
                            height: visible ? implicitHeight : 0
                            text: list.api.translate("Disable proximity")
                            icon.source: "../images/bluetooth.svg"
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
                            icon.color: enabled ? K.Theme.negativeTextColor : ink
                            Accessible.name: text + " · " + row.pairName
                            onTriggered: {
                                forget.active = true
                                // Never replay a request if loading finishes after the row changes.
                                forget.view?.ask()
                            }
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
            Loader {
                id: forget
                readonly property ForgetPair view: item as ForgetPair
                readonly property string removal: list.api.state.keyRemovals?.[row.pairId] ?? ""
                // Keep the dialog and its reply handler until the row is destroyed.
                active: false
                onRemovalChanged: if (removal) active = true
                visible: row.canForget
                enabled: visible
                Layout.fillWidth: true
                Layout.preferredHeight: implicitHeight
                sourceComponent: ForgetPair {
                    api: list.api
                    pairId: row.pairId
                    pairName: row.pairName
                    showButton: false
                    onConfirmingChanged: if (!confirming) options.restoreFocus()
                }
            }
        }
    }
}
