import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC

ColumnLayout {
    id: details
    required property Bridge api
    objectName: "details"
    property var serials: []
    property int requestId: 0
    property string sentName: ""
    function clear() {
        requestId++
        serials = []
        editor.clear()
        sentName = ""
    }
    onVisibleChanged: if (!visible) clear()
    Connections {
        target: details.api
        function onCurrentChanged() { details.clear() }
    }
    RowLayout {
        QQC.Label {
            Layout.fillWidth: true
            textFormat: Text.PlainText
            text: "Firmware  " + (details.api.state.device?.firmware || "—")
            elide: Text.ElideRight
        }
        QQC.Button {
            objectName: "serialToggle"
            flat: true
            text: details.api.translate(details.serials.length ? "Hide serial numbers" : "Show serial numbers")
            onClicked: {
                const id = ++details.requestId
                if (details.serials.length) {
                    details.serials = []
                    return
                }
                details.api.call("SerialNumbers", [], reply => {
                    if (details.requestId !== id || !details.visible) return
                    details.serials = reply.isError ? [null] : JSON.parse(reply.value)
                })
            }
        }
    }
    QQC.Label {
        Layout.fillWidth: true
        visible: details.serials.length > 0
        textFormat: Text.PlainText
        wrapMode: Text.WrapAnywhere
        text: details.serials.map((sn,i) => sn ? ["AirPods",details.api.translate("Left"),
              details.api.translate("Right")][i] + "  " + sn : "").filter(Boolean).join("\n")
              || details.api.translate("Serial number unavailable")
    }
    RowLayout {
        QQC.TextField {
            id: editor
            objectName: "nameEditor"
            Layout.fillWidth: true
            maximumLength: 255
            placeholderText: details.api.state.name || details.api.translate("AirPods name")
            Accessible.name: details.api.translate("AirPods name")
            onAccepted: if (save.enabled) save.clicked()
        }
        QQC.Button {
            id: save
            objectName: "rename"
            text: details.api.translate("Rename")
            enabled: editor.text.trim().length > 0 && editor.text.trim() !== details.api.state.name
            onClicked: {
                details.sentName = editor.text.trim()
                details.api.send("rename", details.sentName)
                editor.clear()
            }
        }
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: !!details.sentName && details.sentName !== details.api.state.name && !details.api.failure
        text: details.api.translate("Name sent. Waiting for AirPods.")
    }
}
