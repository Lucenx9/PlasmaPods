import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    required property string pairId
    required property string pairName
    property bool showButton: true
    readonly property bool confirming: confirm.visible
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

    function ask() {
        confirm.targetPair = pairId
        confirm.open()
    }
    SettingsButton {
        visible: view.showButton
        objectName: "forgetPair"
        api: view.api
        target: view.pairId
        enabled: visible && !!view.pairId && view.removal !== "pending"
        icon.name: "edit-delete"
        icon.color: enabled ? K.Theme.negativeTextColor : ink
        title: view.api.translate("Forget pair…")
        onClicked: view.ask()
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
    CommandButton {
        objectName: "retryKeys"
        api: view.api
        target: view.pairId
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
                columns: cancel.implicitWidth + erase.Layout.minimumWidth + columnSpacing <= confirm.availableWidth ? 2 : 1
                CommandButton {
                    api: view.api
                    id: cancel
                    objectName: "cancelForget"
                    Layout.minimumHeight: 36
                    text: view.api.translate("Cancel")
                    onClicked: confirm.reject()
                }
                CommandButton {
                    api: view.api
                    id: erase
                    objectName: "eraseData"
                    Layout.minimumWidth: Math.max(96, implicitWidth)
                    Layout.minimumHeight: 36
                    icon.name: "edit-delete"
                    icon.color: enabled ? K.Theme.negativeTextColor : ink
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
