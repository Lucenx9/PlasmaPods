import QtQuick.Controls as QQC

// A press held while the pair or the service changes must not act on the new one.
// Set `target` too if the action can change while `pickerSession` stays the same.
QQC.Button {
    id: control
    required property Bridge api
    property alias target: guard.target
    property alias session: guard.session
    PairPressGuard { id: guard; api: control.api; button: control }
}
