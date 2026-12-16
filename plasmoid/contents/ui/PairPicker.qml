import QtQuick
import QtQuick.Controls as QQC

Picker {
    id: picker
    required property Bridge api
    property bool switching: false
    readonly property string selectionContext: JSON.stringify([
        api.current, api.ready, model.map(pair => [pair.id, pair.connected])
    ])
    onSelectionContextChanged: if (popup?.visible) popup.close()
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
    delegate: QQC.ItemDelegate {
        required property int index
        required property var modelData
        width: picker.width
        highlighted: picker.highlightedIndex === index
        contentItem: QQC.Label {
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            text: (modelData.connected ? "●  " : "") + picker.api.pairName(index)
        }
    }
    onActivated: i => {
        const pair = model[i]
        currentIndex = Qt.binding(() => model.findIndex(item => item.id === api.current))
        if (closing || !pair || (pair.id === api.current && api.ready)) return
        switching = true
        api.send("select", pair.id, () => { switching = false })
    }
}
