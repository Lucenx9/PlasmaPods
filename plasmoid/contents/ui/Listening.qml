import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 7

    QQC.Label { text: root.api.translate("Noise Control"); font.bold: true }
    RowLayout {
        Layout.fillWidth: true
        spacing: 3
        Repeater {
            model: [
                [1, root.api.translate("Off"), "off"],
                [3, root.api.translate("Transparency"), "trans"],
                [4, root.api.translate("Adaptive"), "adaptive"],
                [2, root.api.translate("ANC"), "anc"]
            ]
            QQC.AbstractButton {
                id: choice
                required property var modelData
                readonly property int mode: modelData[0]
                readonly property bool selected: root.api.settings.mode === mode
                visible: mode !== 4 || root.api.supports("level")
                objectName: "mode"+mode
                text: modelData[1]
                Layout.fillWidth: true
                Layout.preferredWidth: mode === 3 ? 100 : mode === 1 ? 62 : 83
                Layout.preferredHeight: 67
                enabled: !root.api.state.pending && (root.api.state.modes ?? []).includes(mode)
                opacity: enabled ? 1 : 0.42
                Accessible.name: mode === 2 ? root.api.translate("Noise Cancellation") : text
                Accessible.checked: selected
                onClicked: root.api.send("mode",mode)
                background: Rectangle {
                    radius: 8
                    color: choice.selected ? Qt.alpha(K.Theme.highlightColor,0.21)
                         : Qt.alpha(K.Theme.textColor, choice.hovered ? 0.1 : 0.045)
                    border.color: choice.selected || choice.visualFocus ? K.Theme.highlightColor : "transparent"
                }
                contentItem: ColumnLayout {
                    spacing: 3
                    K.Icon {
                        Layout.alignment: Qt.AlignHCenter
                        source: Qt.resolvedUrl("../images/"+choice.modelData[2]+".svg")
                        isMask: true
                        implicitHeight: 23
                        implicitWidth: 23
                        color: choice.selected ? K.Theme.linkColor : K.Theme.textColor
                    }
                    QQC.Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: choice.text
                        font.bold: choice.selected
                        font.pixelSize: 12
                    }
                }
            }
        }
    }
    RowLayout {
        objectName: "adaptiveLevel"
        visible: root.api.supports("level") && root.api.settings.mode === 4 && root.api.settings.level !== undefined
        QQC.Label { text: root.api.translate("Less noise"); font.pixelSize: 12 }
        QQC.Slider {
            id: level
            objectName: "noiseAllowed"
            Layout.fillWidth: true
            from: 0; to: 100; stepSize: 0
            Keys.onLeftPressed: if (!pressed) root.api.send("level", 100 - Math.max(0, Math.round(value) - 1))
            Keys.onRightPressed: if (!pressed) root.api.send("level", 100 - Math.min(100, Math.round(value) + 1))
            Accessible.name: root.api.translate("Ambient noise allowed")
            value: 100 - (root.api.settings.level ?? 0)
            live: false
            onMoved: if (!pressed) root.api.send("level", 100 - Math.round(value))
            onPressedChanged: if (!pressed) root.api.send("level", 100 - Math.round(value))
        }
        QQC.Label { text: root.api.translate("More noise"); font.pixelSize: 12 }
    }
    QQC.Label {
        visible: text.length > 0
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.state.pending ? root.api.translate("Waiting for AirPods…") :
              root.api.ready && !(root.api.state.modes ?? []).includes(2) ? root.api.translate("Wear both AirPods to use Noise Cancellation.") :
              root.api.supports("level") && root.api.settings.mode === 4 && root.api.settings.level === undefined ? root.api.translate("Adaptive level unavailable") :
              root.api.sent.level !== undefined ? root.api.translate("Adaptive level sent") : ""
    }
}
