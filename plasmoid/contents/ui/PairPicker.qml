import QtQuick
import QtQuick.Controls as QQC

QQC.ComboBox {
    id: picker
    required property Bridge api
    property bool switching: false
    readonly property string pairOrder: JSON.stringify(model.map(pair => pair.id))
    property bool invalidated: false
    onPairOrderChanged: {
        if (!popup?.visible) return
        // Qt can activate the old highlighted index during the exit transition.
        invalidated = true
        popup.close()
    }
    // KDE uses a Menu here. Keep arrow keys and Return on the ComboBox.
    popup.focus: false
    popup.onClosed: invalidated = false
    objectName: "pairPicker"
    Accessible.name: api.translate("Choose AirPods")
    enabled: !switching
    flat: api.ready
    textRole: "name"
    valueRole: "id"
    model: api.state.pairs ?? []
    currentIndex: model.findIndex(pair => pair.id === api.current)
    function pairName(index) {
        const pair = model[index]
        if (!pair) return ""
        const duplicate = model.filter(item => item.name === pair.name).length > 1
        return pair.name + (duplicate ? " (" + (index + 1) + ")" : "")
    }
    displayText: switching ? api.translate("Connecting to AirPods…") :
        currentIndex < 0 ? api.translate("Choose AirPods") : pairName(currentIndex)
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
            text: (modelData.connected ? "●  " : "") + picker.pairName(index)
        }
    }
    onActivated: i => {
        const pair = model[i]
        currentIndex = Qt.binding(() => model.findIndex(item => item.id === api.current))
        if (invalidated || !pair || (pair.id === api.current && api.ready)) return
        switching = true
        api.send("select", pair.id, () => { switching = false })
    }
}
