import QtQuick
import QtQuick.Controls as QQC

Picker {
    id: picker
    required property Bridge api
    property int switchingSession: -1
    readonly property bool switching: switchingSession === api.pickerSession
    readonly property string selectionContext: JSON.stringify([
        api.pickerSession, api.current, api.ready, model.map(pair => [pair.id, pair.connected])
    ])
    onSelectionContextChanged: if (popup?.visible) popup.close()
    objectName: "pairPicker"
    Accessible.name: api.translate("Choose AirPods")
    Accessible.onPressAction: {
        if (!enabled || popup.visible) return
        forceActiveFocus()
        popup.open()
    }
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
    delegate: QQC.ItemDelegate {
        id: row
        required property int index
        required property var modelData
        width: picker.width
        highlighted: picker.highlightedIndex === index
        text: picker.api.pairName(index)
        Accessible.name: text
        Accessible.description: modelData.connected ? picker.api.translate("Connected") : ""
        Accessible.onPressAction: if (picker.popup.opened && picker.enabled) row.clicked()
        contentItem: QQC.Label {
            Accessible.ignored: true
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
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
