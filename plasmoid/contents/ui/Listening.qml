import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 7
    readonly property string adaptiveLabel: api.label("level", api.translate("Ambient noise allowed"), level.awaitingReport)
    readonly property bool oneUnconfirmed: api.state.device?.worn === 1 && api.settings.one === 1
        && (api.sent.one !== undefined || api.state.device?.settings?.one === undefined)

    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        font.bold: true
        text: {
            const title = root.api.translate("Noise Control")
            const saved = root.api.state.savedControls?.mode
            if (!saved || root.api.settings.mode !== undefined) return title
            const names = ["", "Off", "Noise Cancellation", "Transparency", "Adaptive"]
            return title + " · " + root.api.translate(names[saved]) + " · " + root.api.translate("saved")
        }
    }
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
                Accessible.description: mode === 1 ? root.api.offModeWarning : ""
                Accessible.checked: selected
                PairPressGuard { api: root.api; button: choice }
                onClicked: root.api.send("mode",mode)
                background: Rectangle {
                    radius: 8
                    color: choice.selected ? Qt.alpha(K.Theme.highlightColor,0.21)
                         : Qt.alpha(K.Theme.textColor, choice.hovered ? 0.1 : 0.045)
                    border.width: choice.visualFocus ? 2 : 1
                    border.color: choice.visualFocus ? Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
                                : choice.selected ? K.Theme.highlightColor : "transparent"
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
    QQC.Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.offModeWarning
        visible: text.length > 0 && root.api.state.device?.settings?.mode === 1
    }
    RowLayout {
        objectName: "adaptiveLevel"
        visible: root.api.supports("level") && root.api.settings.mode === 4 && root.api.settings.level !== undefined
        QQC.Label { text: root.api.translate("Less noise"); font.pixelSize: 12 }
        PairSlider {
            id: level
            objectName: "noiseAllowed"
            Layout.fillWidth: true
            api: root.api
            Accessible.name: root.adaptiveLabel
            reportedValue: 100 - (root.api.settings.level ?? 0)
            live: false
            setting: "level"
            inverted: true
        }
        QQC.Label { text: root.api.translate("More noise"); font.pixelSize: 12 }
    }
    QQC.Label {
        visible: text.length > 0
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.api.state.pending ? root.api.translate("Waiting for AirPods…") :
              root.oneUnconfirmed ?
                  root.api.translate("AirPods haven’t confirmed noise cancellation with one AirPod.") :
              root.api.sent.allowOff === 1 ?
                  root.api.translate("AirPods haven’t confirmed that Off mode is available.") :
              root.api.ready && root.api.supports("one") && !(root.api.state.modes ?? []).includes(2) ?
                  root.api.translate("Wear both AirPods or turn on Noise Cancellation with One AirPod in Audio and playback.") :
              root.api.settings.mode === 4 && level.awaitingReport ? root.api.translate("Adaptive level sent") :
              root.api.settings.mode === 4 && root.api.state.device?.settings?.level === undefined ?
                  root.adaptiveLabel : ""
    }
}
