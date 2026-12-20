import QtQuick
import QtQuick.Templates as T

QtObject {
    id: guard
    required property Bridge api
    required property T.AbstractButton button
    property string target: ""
    readonly property int session: api.pickerSession
    property bool held: false
    onTargetChanged: cancelPress()
    onSessionChanged: cancelPress()
    function cancelPress() {
        if (!held) return
        // Drop keyboard focus before auto-repeat can start another press.
        button.focus = false
        // A disabled parent already released the grab. Preserve inherited enablement.
        if (button.enabled) {
            cancel.when = true
            cancel.when = false
        }
        held = false
    }
    property Binding cancel: Binding {
        target: guard.button
        property: "enabled"
        when: false
        value: false
    }
    property Connections events: Connections {
        target: guard.button
        function onPressed() { guard.held = true }
        function onCanceled() {
            guard.held = false
            // A disabled button can regain focus when the new output becomes available.
            if (!guard.button.enabled) guard.button.focus = false
        }
        function onReleased() { guard.held = false }
    }
}
