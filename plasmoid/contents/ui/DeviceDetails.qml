import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC

ColumnLayout {
    id: details
    required property Bridge api
    objectName: "details"
    property var serials: []
    property int requestId: 0
    readonly property string reportedName: api.state.name ?? ""
    property var renames: []
    readonly property string sentName: renames[renames.length - 1]?.name ?? ""
    property var pendingRename: null
    function validName(name) {
        if (name.length > 255 || /[\x00-\x1f\x7f-\x9f]/.test(name)) return false
        try {
            // The device packet carries one byte of UTF-8 length.
            return encodeURIComponent(name).replace(/%[0-9A-F]{2}/g, "x").length <= 255
        } catch (error) {
            return false
        }
    }
    function clear() {
        requestId++
        serials = []
        editor.clear()
        renames = []
        pendingRename = null
    }
    onVisibleChanged: if (!visible) clear()
    Connections {
        target: details.api
        function onCurrentChanged() { details.clear() }
    }
    // Other state updates can still carry the original name during a reversal.
    onReportedNameChanged: {
        const index = renames.map(request => request.name).lastIndexOf(reportedName)
        if (index >= 0) renames = renames.slice(index + 1)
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
            property int revision: 0
            onTextChanged: ++revision
            readonly property string candidate: text.trim()
            readonly property bool valid: details.validName(candidate)
            placeholderText: details.reportedName || details.api.translate("AirPods name")
            Accessible.name: details.api.translate("AirPods name")
            onAccepted: if (save.enabled) save.clicked()
        }
        QQC.Button {
            id: save
            objectName: "rename"
            text: details.api.translate("Rename")
            readonly property bool canRevert: !!details.sentName && details.sentName !== details.reportedName
            enabled: editor.valid && editor.candidate.length > 0 &&
                editor.candidate !== details.pendingRename?.name &&
                (editor.candidate !== details.reportedName || canRevert)
            onClicked: {
                const revision = editor.revision
                const request = {name: editor.candidate}
                details.pendingRename = request
                details.renames = details.renames.concat([request])
                details.api.send("rename", request.name, accepted => {
                    // A rejection leaves the previous request available for a reversal.
                    const index = details.renames.indexOf(request)
                    if (!accepted) details.renames = details.renames.filter(item => item !== request)
                    else if (index > 0) details.renames = details.renames.slice(index)
                    if (details.pendingRename !== request) return
                    details.pendingRename = null
                    if (accepted && editor.revision === revision && !editor.inputMethodComposing) editor.clear()
                })
            }
        }
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: !editor.valid || (!!details.sentName && !details.api.failure)
        text: details.api.translate(editor.valid ? "Name sent. Waiting for AirPods." : "Invalid AirPods name")
    }
}
