import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 7
    readonly property string adaptiveLabel: api.label("level", api.translate("Ambient noise allowed"), level.awaitingReport)

    function unconfirmedPermission(key) {
        return api.ready && api.supports(key) && api.settings[key] === 1
            && (api.sent[key] !== undefined || api.state.device?.settings?.[key] === undefined)
    }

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
        id: modes
        Layout.fillWidth: true
        spacing: 3
        readonly property var choices: [
            [1, root.api.translate("Off"), "off"],
            [3, root.api.translate("Transparency"), "trans"],
            [4, root.api.translate("Adaptive"), "adaptive"],
            [2, root.api.translate("ANC"), "anc"]
        ]
        // Equal buttons read as one control. A narrow popup still keeps each bold caption legible.
        readonly property real buttonWidth: Math.max(50, ...choices.map(choice => bold.advanceWidth(choice[1]) + 14))
        FontMetrics { id: bold; font.pixelSize: 12; font.bold: true }
        Repeater {
            model: modes.choices
            QQC.AbstractButton {
                id: choice
                required property var modelData
                readonly property int mode: modelData[0]
                readonly property bool selected: root.api.settings.mode === mode
                visible: mode !== 4 || root.api.supports("level")
                objectName: "mode"+mode
                text: modelData[1]
                Layout.fillWidth: true
                // Reserve the selected caption's width even before the user switches modes.
                Layout.minimumWidth: Math.max(50, bold.advanceWidth(text) + 14)
                Layout.preferredWidth: modes.buttonWidth
                Layout.preferredHeight: 67
                enabled: !root.api.state.pending && (root.api.state.modes ?? []).includes(mode)
                opacity: enabled ? 1 : 0.65
                Accessible.name: mode === 2 ? root.api.translate("Noise Cancellation") : text
                Accessible.description: mode === 1 ? root.api.offModeWarning : ""
                Accessible.checked: selected
                PairPressGuard { api: root.api; button: choice }
                onClicked: root.api.send("mode",mode)
                background: Rectangle {
                    radius: 8
                    color: choice.down ? Qt.alpha(K.Theme.highlightColor, 0.32)
                         : choice.selected ? Qt.alpha(K.Theme.highlightColor, 0.21)
                         : Qt.alpha(K.Theme.textColor, choice.hovered ? 0.1 : 0.045)
                    border.width: choice.visualFocus ? 2 : 1
                    border.color: choice.visualFocus ? Qt.tint(K.Theme.textColor, Qt.alpha(K.Theme.highlightColor, 0.65))
                                : choice.selected ? K.Theme.highlightColor : "transparent"
                }
                contentItem: ColumnLayout {
                    spacing: 3
                    SymbolIcon {
                        Layout.alignment: Qt.AlignHCenter | Qt.AlignBottom
                        symbol: Qt.resolvedUrl("../images/"+choice.modelData[2]+".svg")
                        size: 23
                        color: choice.selected ? root.K.Theme.linkColor : root.K.Theme.textColor
                    }
                    QQC.Label {
                        id: label
                        Layout.alignment: Qt.AlignHCenter | Qt.AlignTop
                        text: choice.text
                        color: root.K.Theme.textColor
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
              root.api.state.device?.worn === 1 && root.unconfirmedPermission("one") ?
                  root.api.translate("AirPods haven’t confirmed noise cancellation with one AirPod.") :
              root.unconfirmedPermission("allowOff") ?
                  root.api.translate("AirPods haven’t confirmed that Off mode is available.") :
              root.api.ready && root.api.supports("one") && !(root.api.state.modes ?? []).includes(2) ?
                  root.api.translate("Wear both AirPods or turn on Noise Cancellation with One AirPod in Audio and playback.") :
              root.api.settings.mode === 4 && level.awaitingReport ? root.api.translate("Adaptive level sent") :
              root.api.settings.mode === 4 && (root.api.state.device?.settings?.level === undefined ||
                                                root.api.sent.level !== undefined) ? root.adaptiveLabel : ""
    }
}
