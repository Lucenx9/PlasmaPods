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
    QQC.Label {
        objectName: "earPositions"
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        readonly property var positions: details.api.state.device?.positions
        visible: !!positions && !details.api.headphones
        readonly property var labels: ({
            inEar: "in ear", outOfEar: "out of ear", inCase: "in case", disconnected: "disconnected"
        })
        text: !visible ? "" : positions.map((position, index) =>
            details.api.translate(index ? "Secondary" : "Primary") + " · " +
            details.api.translate(labels[position])).join("    ")
        font.pixelSize: 12
        opacity: 0.85
    }
    QQC.Label {
        objectName: "versions"
        Layout.fillWidth: true
        textFormat: Text.PlainText
        wrapMode: Text.WrapAnywhere
        text: {
            const device = details.api.state.device
            const values = [device?.firmware || "—", ...(device?.extra_firmware ?? [])]
            const labels = ["Firmware", "Firmware 2", "Software", details.api.translate("Version 3")]
            return values.map((value, i) => value ? labels[i] + "  " + value : "").filter(Boolean).join("\n")
        }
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
