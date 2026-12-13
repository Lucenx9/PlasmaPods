pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: mic
    required property Bridge api
    readonly property bool sides: api.supports("microphone")
    readonly property string phase: api.state.hdMic ?? ""
    readonly property bool enabledHD: api.micEnabled
    readonly property var choices: ["Automatic", "Right", "Left"].map(label => api.translate(label))
    readonly property string side: choices[api.settings.microphone] ?? "—"
    visible: sides || phase !== ""
    Layout.fillWidth: true
    spacing: K.Units.smallSpacing

    Connections {
        target: mic.api
        function onCurrentChanged() { options.close() }
    }
    onVisibleChanged: if (!visible) options.close()
    RowLayout {
        Layout.fillWidth: true
        QQC.Label {
            id: label
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: mic.api.label("microphone", mic.api.translate("Microphone"))
        }
        QQC.Button {
            id: picker
            objectName: "micPicker"
            Layout.minimumHeight: 40
            icon.name: "arrow-down"
            text: mic.sides ? mic.side + (mic.enabledHD ? " · HD" : "")
                : mic.api.translate(mic.enabledHD ? "High quality" : "Standard")
            Accessible.name: label.text + " · " + text
            onClicked: {
                options.returnReason = focusReason
                options.open()
            }
            QQC.Menu {
                id: options
                objectName: "micOptions"
                property int returnReason: Qt.PopupFocusReason
                width: mic.phase === "" ? implicitWidth : Math.max(implicitWidth, hdOption.implicitWidth + leftPadding + rightPadding)
                x: picker.width - width
                y: picker.height
                margins: K.Units.smallSpacing
                onClosed: {
                    if (!picker.visible) return
                    picker.forceActiveFocus(returnReason)
                    // The popup may already have restored focus with a non-keyboard reason.
                    picker.focusReason = returnReason
                }
                Instantiator {
                    onObjectAdded: (index, item) => options.insertItem(index, item)
                    onObjectRemoved: (index, item) => options.removeItem(item)
                    model: mic.sides ? mic.choices : []
                    delegate: QQC.MenuItem {
                        required property int index
                        required property string modelData
                        objectName: "micSide" + index
                        text: modelData
                        checkable: true
                        checked: mic.api.settings.microphone === index
                        onTriggered: {
                            checked = Qt.binding(() => mic.api.settings.microphone === index)
                            if (!checked) mic.api.send("microphone", index)
                        }
                    }
                }
                QQC.MenuSeparator {
                    visible: mic.sides && mic.phase !== ""
                    height: visible ? implicitHeight : 0
                }
                QQC.MenuItem {
                    id: hdOption
                    objectName: "hdMic"
                    text: mic.api.translate("HD microphone (Experimental)")
                    visible: mic.phase !== ""
                    height: visible ? implicitHeight : 0
                    enabled: visible
                    checkable: true
                    checked: mic.enabledHD
                    onTriggered: {
                        checked = Qt.binding(() => mic.enabledHD)
                        mic.api.send("hdMic", Number(!mic.enabledHD))
                    }
                }
            }
        }
    }
    QQC.Label {
        objectName: "micStatus"
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        visible: text.length > 0
        color: mic.phase === "failed" ? K.Theme.negativeTextColor : K.Theme.textColor
        text: {
            switch (mic.phase) {
            case "opening": return mic.api.translate("Preparing the microphone…")
            case "ready": return mic.api.translate("Select PlasmaPods HD as the input in your app.")
            case "starting":
            case "active": return mic.api.captureStatus
            case "failed": return mic.api.translate("HD unavailable. Check PipeWire and FFmpeg or try again.")
            default: return ""
            }
        }
    }
}
