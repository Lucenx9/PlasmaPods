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
    SettingPicker {
        api: root.api
        objectName: "languagePicker"
        Accessible.name: label.text
        model: [root.api.translate("System"), "English", "Italiano"]
        reportedIndex: root.api.state.language ?? 0
        onActivated: index => submit("language", index)
    }
}
