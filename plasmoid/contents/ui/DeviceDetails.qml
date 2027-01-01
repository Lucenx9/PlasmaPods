import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

ColumnLayout {
    id: details
    required property Bridge api
    objectName: "details"
    spacing: 8
    readonly property real actionWidth: Math.max(save.implicitWidth, reveal.implicitWidth, 8 * editor.font.pixelSize)
    property var serials: []
    property int requestId: 0
    readonly property int session: api.pickerSession
    readonly property string reportedName: api.state.name ?? ""
    property string previousName: ""
    property var renames: []
    readonly property var latestRename: renames[renames.length - 1]
    readonly property string sentName: latestRename?.name ?? ""
    readonly property bool awaitingName: !!sentName && sentName !== reportedName
    property int renameId: 0
    function validName(name) {
        if (name.length > 255 || /[\x00-\x1f\x7f-\x9f]/.test(name)) return false
        try {
            // The device packet carries one byte of UTF-8 length.
            return encodeURIComponent(name).replace(/%[0-9A-F]{2}/g, "x").length <= 255
        } catch (error) {
            return false
        }
    }
    function toggleSerials() {
        const id = ++details.requestId
        if (details.serials.length) {
            details.serials = []
            return
        }
        const pair = details.api.current
        const revision = details.api.revision
        const session = details.api.state.sessionRevision
        details.api.call("SerialNumbers", [], reply => {
            if (details.requestId !== id || !details.visible) return
            const serials = reply.isError ? [null] : JSON.parse(reply.value)
            if (!serials.some(sn => sn)) {
                details.serials = serials
                return
            }
            // SerialNumbers has no pair ID. An empty cursor reads the service's
            // current snapshot immediately, even when the long poll is behind.
            details.api.call("Wait", [""], state => {
                if (details.requestId !== id || !details.visible) return
                let snapshot
                try {
                    snapshot = state.isError ? null : JSON.parse(String(state.value))
                } catch (error) {
                    snapshot = null
                }
                const next = snapshot?.revision ?? 0
                const unchanged = session === undefined ? next === revision
                    : snapshot?.sessionRevision === session && next >= revision
                details.serials = unchanged && snapshot?.current === pair && snapshot.status === "ready"
                    ? serials : [null]
            })
        })
    }
    function clearEditor() {
        requestId++
        renameId++
        serials = []
        editor.clear()
    }
    // Closing the page hides private details, but a rename can still be in flight.
    onVisibleChanged: if (!visible) clearEditor()
    onSessionChanged: {
        clearEditor()
        renames = []
    }
    // Consecutive retries can share a report. New → Old → New needs both New entries.
    onReportedNameChanged: {
        const previous = previousName
        previousName = reportedName
        let index = renames.findIndex(request => request.name === reportedName)
        if (index < 0) {
            // Wait can skip several reversals. If a newer one fails, an older
            // return to the previous name must not reappear after this alias.
            for (let i = renames.length - 1; i >= 0; --i) {
                const request = renames[i]
                if (request.name !== previous) continue
                if (!request.accepted) request.changedAt = api.state.revision
                else if (!request.published || api.state.revision > request.published) {
                    renames = renames.slice(i + 1)
                    break
                }
            }
            return
        }
        while (renames[index]?.name === reportedName) ++index
        renames = renames.slice(index)
    }
    GridLayout {
        id: nameRow
        Layout.fillWidth: true
        columns: width < editor.font.pixelSize * 20 ? 1 : 2
        columnSpacing: 6
        QQC.TextField {
            id: editor
            objectName: "nameEditor"
            Layout.fillWidth: true
            property int revision: 0
            onTextChanged: ++revision
            readonly property string candidate: text.trim()
            readonly property bool valid: details.validName(candidate)
            placeholderText: details.api.translate("New name")
            Accessible.name: details.api.translate("AirPods name")
            onAccepted: if (save.enabled) save.clicked()
        }
        CommandButton {
            id: save
            objectName: "rename"
            Layout.preferredWidth: details.actionWidth
            Layout.fillWidth: parent.columns === 1
            api: details.api
            text: details.api.translate("Rename")
            enabled: editor.valid && editor.candidate.length > 0 &&
                (editor.candidate !== details.sentName || details.latestRename?.accepted === true) &&
                (editor.candidate !== details.reportedName || details.awaitingName)
            onClicked: {
                const id = ++details.renameId
                const revision = editor.revision
                const request = {name: editor.candidate}
                details.renames = details.renames.concat([request])
                details.api.send("rename", request.name, (accepted, published) => {
                    if (accepted && published && request.changedAt > published) {
                        // Keep any newer rename, even if its reply is still on the way.
                        details.renames = details.renames.slice(details.renames.indexOf(request) + 1)
                    } else {
                        details.renames = accepted
                            ? details.renames.map(item => item === request ? {name: request.name, accepted, published} : item)
                            : details.renames.filter(item => item !== request)
                    }
                    if (accepted && id === details.renameId && editor.revision === revision &&
                            !editor.inputMethodComposing) editor.clear()
                })
            }
        }
    }
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: !editor.valid
        Accessible.role: Accessible.AlertMessage
        color: BatteryText.readable(K.Theme.negativeTextColor, K.Theme.backgroundColor, K.Theme.textColor)
        text: details.api.translate("Invalid AirPods name")
    }
    // One table keeps every value on one edge, whatever the label width.
    GridLayout {
        id: versions
        objectName: "versions"
        Layout.fillWidth: true
        columns: 2
        columnSpacing: 12
        rowSpacing: 4
        readonly property var serialRows: details.serials.map((sn, i) => [["AirPods",
            details.api.translate("Left"), details.api.translate("Right")][i], sn]).filter(row => row[1])
        readonly property var firmwareRows: {
            const device = details.api.state.device
            const values = [device?.firmware || "—", ...(device?.extra_firmware ?? [])]
            const labels = ["Firmware", "Firmware 2", "Software", details.api.translate("Version 3")]
            return values.map((value, i) => [labels[i], value]).filter(row => row[1])
        }
        component Fields: Repeater {
            id: fields
            required property var entries
            model: [].concat(...entries)
            QQC.Label {
                required property string modelData
                required property int index
                readonly property bool value: index % 2 === 1
                objectName: value ? "value" : ""
                // Read each row as one node so a value never loses its label.
                Accessible.ignored: !value
                Accessible.name: value ? fields.model[index - 1] + " " + modelData : modelData
                text: modelData
                textFormat: Text.PlainText
                horizontalAlignment: value ? Text.AlignRight : Text.AlignLeft
                opacity: value ? 1 : 0.8
                wrapMode: value ? Text.WrapAnywhere : Text.NoWrap
                Layout.fillWidth: value
                Layout.alignment: Qt.AlignTop
            }
        }
        Fields { entries: versions.firmwareRows }
        RowLayout {
            Layout.columnSpan: 2
            Layout.fillWidth: true
            QQC.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: details.api.translate("Serial numbers")
                opacity: 0.8
                Accessible.ignored: true
            }
            CommandButton {
                id: reveal
                objectName: "serialToggle"
                Layout.preferredWidth: nameRow.columns === 1 ? implicitWidth : details.actionWidth
                api: details.api
                target: details.serials.length ? "hide" : "show"
                icon.name: details.serials.length ? "view-hidden" : "view-visible"
                text: details.api.translate(details.serials.length ? "Hide" : "Show")
                Accessible.name: details.api.translate(details.serials.length ? "Hide serial numbers" : "Show serial numbers")
                onClicked: details.toggleSerials()
            }
        }
        Fields { entries: versions.serialRows }
    }
    QQC.Label {
        objectName: "serialUnavailable"
        Layout.fillWidth: true
        visible: details.serials.length > 0 && !versions.serialRows.length
        wrapMode: Text.Wrap
        text: details.api.translate("Serial number unavailable")
    }
}
