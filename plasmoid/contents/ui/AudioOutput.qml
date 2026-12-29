import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as K

ColumnLayout {
    id: sound
    required property Bridge api
    readonly property var choice: api.outputChoice
    spacing: 0

    GridLayout {
        id: route
        visible: sound.choice.available && sound.api.state.default_output != null
        Layout.fillWidth: true
        Layout.fillHeight: false
        // The pending label can be wider than the button. Keep the same columns through the switch.
        readonly property real titleSpace: width - columnSpacing
            - Math.ceil(Math.max(makeDefault.implicitWidth, switching.implicitWidth))
        columns: titleSpace < shortTitle.advanceWidth ? 1 : 2
        rowSpacing: 0
        QQC.Label {
            id: outputTitle
            objectName: "outputTitle"
            Layout.fillWidth: true
            font.bold: true
            text: route.columns === 1 || route.titleSpace >= fullTitle.advanceWidth ? fullTitle.text : shortTitle.text
            TextMetrics { id: fullTitle; font: outputTitle.font; text: sound.api.translate("Audio output") }
            TextMetrics { id: shortTitle; font: outputTitle.font; text: sound.api.translate("Output") }
        }
        RowLayout {
            visible: sound.choice.isDefault || sound.choice.pending
            Layout.alignment: Qt.AlignRight
            Layout.minimumHeight: Math.max(32, makeDefault.implicitHeight)
            SymbolIcon {
                visible: sound.choice.isDefault
                symbol: Qt.resolvedUrl("../images/check.svg")
                size: 16
                color: K.Theme.positiveTextColor
                Accessible.ignored: true
            }
            QQC.Label {
                objectName: "outputStatus"
                visible: sound.choice.isDefault
                text: sound.api.translate("Default")
                Accessible.name: sound.api.translate("Default audio output")
            }
            QQC.Label {
                id: switching
                objectName: "switchingOutput"
                visible: sound.choice.pending
                text: sound.api.translate("Switching output…")
            }
        }
        CommandButton {
            id: makeDefault
            objectName: "setDefaultOutput"
            api: sound.api
            session: sound.choice.session
            Layout.minimumHeight: 32
            Layout.alignment: Qt.AlignRight
            Layout.fillWidth: route.columns === 1
            visible: sound.choice.canSelect && !sound.choice.pending
            enabled: visible
            text: api.translate("Set as default")
            Accessible.role: Accessible.Button
            Accessible.name: api.translate("Use as default audio output")
            onClicked: {
                if (visualFocus) volumeSlider.forceActiveFocus(Qt.TabFocusReason)
                sound.choice.select(1)
            }
        }
    }

    RowLayout {
        Layout.fillHeight: false
        Layout.minimumHeight: 32
        SymbolIcon {
            visible: !sound.choice.available
            symbol: Qt.resolvedUrl("../images/headphones.svg")
            size: 22
            color: K.Theme.textColor
            Accessible.ignored: true
        }
        IconButton {
            id: muteButton
            PairPressGuard { api: sound.api; button: muteButton; target: sound.choice.session + ":" + mute.value }
            objectName: "mute"
            visible: sound.choice.available
            enabled: sound.choice.available && sound.api.state.muted != null
            ChoiceDraft {
                id: mute
                api: sound.api
                setting: "mute"
                session: sound.choice.session
                readonly property bool value: draft ?? sound.api.state.muted ?? false
            }
            icon.source: mute.value ? "../images/muted.svg" : "../images/volume.svg"
            Accessible.name: mute.value ? sound.api.translate("Unmute") : sound.api.translate("Mute")
            QQC.ToolTip.text: Accessible.name
            QQC.ToolTip.delay: K.Units.toolTipDelay
            QQC.ToolTip.visible: visible && enabled && (hovered || visualFocus) && QQC.ToolTip.text.length > 0
            onClicked: mute.select(Number(!mute.value))
        }
        ChoiceDraft {
            id: volume
            api: sound.api
            setting: "volume"
            session: sound.choice.session
        }
        PairSlider {
            id: volumeSlider
            objectName: "volume"
            visible: sound.choice.available
            enabled: sound.choice.available
            Layout.fillWidth: true
            api: sound.api
            targetValue: volume.draft ?? sound.api.state.volume ?? 0
            Accessible.name: sound.api.translate("AirPods volume")
            available: sound.choice.available
            inputSession: sound.choice.session
            inFlight: volume.inFlight.length
            onSelected: amount => volume.select(amount)
        }
        QQC.Label {
            id: volumeLabel
            objectName: "volumeLabel"
            // Reserve the widest reading so the slider keeps its length as the volume changes.
            Layout.minimumWidth: Math.ceil(widestVolume.advanceWidth)
            Layout.fillWidth: !sound.choice.available
            wrapMode: Text.Wrap
            horizontalAlignment: sound.choice.available ? Text.AlignRight : Text.AlignLeft
            text: !sound.choice.available ? sound.api.translate("Output unavailable")
                : Math.round(volumeSlider.canceled ? volumeSlider.targetValue : volumeSlider.value) + "%"
            TextMetrics { id: widestVolume; font: volumeLabel.font; text: "100%" }
        }
    }
}
