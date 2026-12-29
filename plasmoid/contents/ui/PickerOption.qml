import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Templates as T
import org.kde.kirigami as K

QQC.ItemDelegate {
    id: option
    K.Theme.inherit: false
    K.Theme.colorSet: K.Theme.Button
    required property int index
    required property T.ComboBox picker
    required property bool closing
    width: ListView.view?.width ?? 0
    // A press held while the popup closes would still activate the option on release.
    enabled: picker.popup.visible && !closing
    highlighted: picker.highlightedIndex === index
    Accessible.selected: picker.currentIndex === index
    Accessible.onPressAction: if (picker.popup.opened && picker.enabled) option.clicked()
    leftPadding: 10
    rightPadding: 32
    verticalPadding: 6
    leftInset: 0
    rightInset: 0
    topInset: 0
    bottomInset: 0
    background: MenuHighlight { item: option; highlighted: option.highlighted }
    indicator: SelectionMark { visible: option.picker.currentIndex === option.index }
    contentItem: QQC.Label {
        text: option.text
        textFormat: Text.PlainText
        elide: Text.ElideMiddle
        color: K.Theme.textColor
        verticalAlignment: Text.AlignVCenter
        Accessible.ignored: true
    }
}
