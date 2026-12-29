import QtQuick
import QtQuick.Templates as T
import org.kde.kirigami as K

Rectangle {
    id: face
    required property T.Control control
    required property bool down
    property bool flat: false
    property bool emphasized: false
    K.Theme.inherit: false
    K.Theme.colorSet: K.Theme.Button
    radius: 7
    readonly property color ink: K.Theme.textColor
    readonly property color accent: K.Theme.highlightColor
    // Tinting transparent black would darken the accent on flat controls.
    function tint(tone, amount) {
        const overlay = Qt.alpha(tone, amount)
        return flat ? overlay : Qt.tint(K.Theme.backgroundColor, overlay)
    }
    color: !control.enabled && !emphasized ? Qt.alpha(ink, flat ? 0 : 0.045)
           : down ? tint(accent, 0.25)
           : emphasized ? tint(accent, control.hovered ? 0.26 : 0.18)
           : control.hovered ? tint(ink, 0.07)
           : flat ? "transparent" : K.Theme.backgroundColor
    border.width: control.visualFocus ? 2 : 1
    border.color: control.visualFocus ? Qt.tint(ink, Qt.alpha(accent, 0.65))
                  : down || emphasized ? Qt.alpha(accent, 0.8)
                  : flat ? "transparent" : Qt.alpha(ink, !control.enabled ? 0.10 : control.hovered ? 0.36 : 0.18)
}
