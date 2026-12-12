import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC

RowLayout {
    id: root
    required property Bridge api
    QQC.Label {
        id: label
        text: root.api.translate("Language")
        Layout.fillWidth: true
    }
    QQC.ComboBox {
        objectName: "languagePicker"
        Accessible.name: label.text
        model: [root.api.translate("System"), "English", "Italiano"]
        currentIndex: root.api.state.language ?? 0
        onActivated: index => root.api.send("language", index)
    }
}
