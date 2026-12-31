import QtQuick

Toggle {
    id: control
    required property string setting
    required property string title
    objectName: setting
    visible: api.supports(setting)
    enabled: visible
    text: title
    enabledValue: !!choice.value
    onChange: value => choice.select(Number(value))

    HardwareChoice {
        id: choice
        api: control.api
        setting: control.setting
        title: control.title
    }
}
