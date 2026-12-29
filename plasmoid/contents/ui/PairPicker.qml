pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC

Picker {
    id: pairField
    required property Bridge api
    property int switchingSession: -1
    readonly property bool switching: switchingSession === api.pickerSession
    readonly property string selectionContext: JSON.stringify([
        api.pickerSession, api.current, api.ready, model.map(pair => [pair.id, pair.connected])
    ])
    inputSession: selectionContext
    objectName: "pairPicker"
    Accessible.name: api.translate("Choose AirPods")
    enabled: visible && !switching
    flat: api.ready
    textRole: "name"
    valueRole: "id"
    model: api.state.pairs ?? []
    currentIndex: model.findIndex(pair => pair.id === api.current)
    displayText: switching ? api.translate("Connecting to AirPods…") :
        currentIndex < 0 ? api.translate("Choose AirPods") : api.pairName(currentIndex)
    font.bold: api.ready
    font.pixelSize: api.ready ? 17 : 14
    delegate: PickerOption {
        id: row
        required property var modelData
        picker: pairField
        closing: pairField.closing
        text: pairField.api.pairName(index)
        Accessible.name: text
        Accessible.description: modelData.connected ? pairField.api.translate("Connected") : ""
        contentItem: QQC.Label {
            Accessible.ignored: true
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            verticalAlignment: Text.AlignVCenter
            text: (row.modelData.connected ? "●  " : "") + row.text
        }
    }
    onActivated: i => {
        const pair = model[i]
        currentIndex = Qt.binding(() => model.findIndex(item => item.id === api.current))
        if (closing || !pair || (pair.id === api.current && api.ready)) return
        const session = api.pickerSession
        switchingSession = session
        api.send("select", pair.id, () => {
            if (switchingSession === session) switchingSession = -1
        })
    }
}
