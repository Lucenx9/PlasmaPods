import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC

ColumnLayout {
    id: view
    required property Bridge api
    required property string pairId
    required property string pairName
    property bool showName: false
    readonly property string removal: api.state.keyRemovals?.[pairId] ?? ""
    Timer { id: success; interval: 5000 }
    spacing: 6
    Layout.fillWidth: true

    function reset() {
        confirm.close()
        success.stop()
    }
    // A row can be reused for another pair while its button still owns a press.
    property bool changingPair: false
    enabled: !changingPair
    onPairIdChanged: {
        reset()
        if (action.pressed) action.focus = false
        if (retry.pressed) retry.focus = false
        const focused = action.activeFocus ? action : retry.activeFocus ? retry : null
        const reason = focused?.focusReason
        changingPair = true
        changingPair = false
        if (focused?.activeFocus) focused.focusReason = reason
    }
    onVisibleChanged: if (!visible) reset()
    Connections {
        target: view.api
        function onCurrentChanged() { view.reset() }
    }

    QQC.Button {
        id: action
        objectName: "forgetPair"
        Layout.fillWidth: true
        Layout.minimumHeight: 36
        enabled: !!view.pairId && view.removal !== "pending"
        icon.name: "edit-delete"
        readonly property string caption: view.api.translate("Forget pair…") + (view.showName ? " · " + view.pairName : "")
        text: caption.replace(/&/g, "&&")
        Accessible.name: caption
        QQC.ToolTip.text: caption
        QQC.ToolTip.visible: (hovered || visualFocus) && implicitWidth > width
        onClicked: {
            confirm.targetPair = view.pairId
            confirm.open()
        }
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: text.length > 0
        text: view.removal === "pending" ? view.api.translate("Removing proximity keys from KWallet…") :
              view.removal === "failed" ? view.api.translate("KWallet could not confirm removal of the proximity keys. If you never enabled proximity, no action is needed.") :
              success.running ? view.api.translate("Local settings and battery history deleted.") : ""
    }
    QQC.Button {
        id: retry
        objectName: "retryKeys"
        visible: view.removal === "failed"
        Layout.fillWidth: true
        icon.name: "view-refresh"
        text: view.api.translate("Retry key removal")
        onClicked: view.api.send("retryKeys", view.pairId)
    }
    QQC.Dialog {
        id: confirm
        objectName: "confirmForget"
        property string targetPair: ""
        onAboutToHide: targetPair = ""
        parent: QQC.Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(360, (parent?.width ?? 335) - 24)
        modal: true
        focus: true
        title: view.api.translate("Forget pair?")
        onOpened: cancel.forceActiveFocus(Qt.TabFocusReason)
        contentItem: ColumnLayout {
            spacing: 12
            QQC.Label {
                objectName: "forgetName"
                Layout.fillWidth: true
                text: view.pairName
                textFormat: Text.PlainText
                font.bold: true
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideMiddle
            }
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: view.api.translate("This permanently deletes this pair’s settings, listening profiles, battery history and proximity keys in KWallet.")
            }
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: view.api.translate("Bluetooth pairing and other devices are unchanged.")
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                QQC.Button {
                    id: cancel
                    objectName: "cancelForget"
                    Layout.minimumHeight: 36
                    text: view.api.translate("Cancel")
                    onClicked: confirm.reject()
                }
                QQC.Button {
                    objectName: "eraseData"
                    Layout.minimumHeight: 36
                    icon.name: "edit-delete"
                    text: view.api.translate("Delete data")
                    onClicked: confirm.accept()
                }
            }
        }
        onAccepted: {
            const id = targetPair
            if (!id || id !== view.pairId) return
            success.stop()
            view.api.send("forgetPair", id, ok => {
                if (ok && id === view.pairId) success.restart()
            })
        }
    }
}
