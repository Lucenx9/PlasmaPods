import QtQuick
import QtQuick.Controls as QQC
import org.kde.kirigami as K

Picker {
    id: picker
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
    // Plasma's style paints the text itself, ignoring font, and other styles cut long names
    // before the pair number. As a title, replace that text with a label.
    readonly property alias title: title
    // Fusion draws its focus frame inside contentItem, so keep the item and clear only its text.
    Binding { target: picker.contentItem; property: "color"; value: "transparent"; when: picker.flat }
    Binding {
        target: picker.background
        property: "text"
        value: ""
        when: picker.flat && picker.paintsText
    }
    // The background is created on demand. Reading it in the binding above would loop.
    property bool paintsText: false
    Component.onCompleted: paintsText = "text" in background
    QQC.Label {
        id: title
        visible: picker.flat
        anchors.fill: parent
        anchors.leftMargin: 6
        // Leave room for the style's menu arrow.
        anchors.rightMargin: height
        verticalAlignment: Text.AlignVCenter
        font: picker.font
        text: picker.displayText
        textFormat: Text.PlainText
        elide: Text.ElideMiddle
        Accessible.ignored: true
    }
    // Some styles, including Kvantum, draw no focus frame on a flat combo box.
    Rectangle {
        anchors.fill: parent
        visible: picker.flat && picker.visualFocus
        color: "transparent"
        radius: 4
        border.width: 2
        border.color: Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
    }
    delegate: QQC.ItemDelegate {
        id: row
        required property int index
        required property var modelData
        width: picker.width
        // A press held while the popup closes would still activate the option on release.
        enabled: picker.popup.visible && !picker.closing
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
