import QtQuick

Toggle {
    id: control
    required property string setting
    required property string title
    readonly property bool unconfirmed: choice.pending?.state === "unconfirmed"
    objectName: setting
    visible: api.supports(setting)
    enabled: visible
    text: choice.label
    known: choice.value !== undefined
    fallback: choice.fallback
    enabledValue: !!choice.value
    onChange: value => choice.select(Number(value))

    HardwareChoice {
        id: choice
        api: control.api
        setting: control.setting
        title: control.title
    }
}
