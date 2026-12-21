import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC

ColumnLayout {
    id: view
    required property Bridge api
    required property string pairId
    required property string pairName
    property bool showName: false
    property int requestId: 0
    readonly property string removal: api.state.keyRemovals?.[pairId] ?? ""
    Timer { id: success; interval: 5000 }
    spacing: 6
    Layout.fillWidth: true

    function reset() {
        requestId++
        confirm.close()
        success.stop()
    }
    onPairIdChanged: reset()
    onVisibleChanged: if (!visible) reset()
    Connections {
        target: view.api
        function onCurrentChanged() { view.reset() }
        function onPickerSessionChanged() { view.reset() }
    }

    SettingsButton {
        id: action
        objectName: "forgetPair"
        PairPressGuard { api: view.api; button: action; target: view.pairId }
        enabled: !!view.pairId && view.removal !== "pending"
        icon.name: "edit-delete"
        title: view.api.translate("Forget pair…")
        pairName: view.showName ? view.pairName : ""
        onClicked: {
            confirm.targetPair = view.pairId
            confirm.open()
        }
    }
    QQC.Label {
        objectName: "forgetStatus"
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
        PairPressGuard { api: view.api; button: retry; target: view.pairId }
        visible: view.removal === "failed"
        enabled: visible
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
        onOpened: {
            warning.contentY = 0
            cancel.forceActiveFocus(Qt.TabFocusReason)
        }
        contentItem: ColumnLayout {
            spacing: 12
            Keys.onUpPressed: scrollBar.decrease()
            Keys.onDownPressed: scrollBar.increase()
            QQC.Label {
                objectName: "forgetName"
                Layout.fillWidth: true
                text: view.pairName
                textFormat: Text.PlainText
                font.bold: true
                elide: Text.ElideMiddle
            }
            Flickable {
                id: warning
                objectName: "forgetWarning"
                Layout.fillHeight: true
                Layout.fillWidth: true
                implicitHeight: contentHeight
                contentHeight: message.implicitHeight
                clip: true
                QQC.ScrollBar.vertical: QQC.ScrollBar { id: scrollBar }
                QQC.Label {
                    id: message
                    width: Math.max(0, warning.width - scrollBar.implicitWidth)
                    wrapMode: Text.Wrap
                    text: view.api.translate("This permanently deletes this pair’s settings, listening profiles, battery history and proximity keys in KWallet.") +
                          "\n\n" + view.api.translate("Bluetooth pairing and other devices are unchanged.")
                }
            }
            GridLayout {
                Layout.alignment: Qt.AlignRight
                columns: cancel.implicitWidth + erase.implicitWidth + columnSpacing <= confirm.availableWidth ? 2 : 1
                QQC.Button {
                    id: cancel
                    objectName: "cancelForget"
                    Layout.minimumHeight: 36
                    text: view.api.translate("Cancel")
                    onClicked: confirm.reject()
                }
                QQC.Button {
                    id: erase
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
            const request = ++view.requestId
            success.stop()
            view.api.send("forgetPair", id, ok => {
                if (ok && request === view?.requestId) success.restart()
            })
        }
    }
}
