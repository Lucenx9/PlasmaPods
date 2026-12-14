import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: view
    required property Bridge api
    spacing: 5
    readonly property int duckMode: api.state.duckMode ?? 0
    SettingsButton {
        objectName: "output"
        title: view.api.state.volume == null ? view.api.translate("Output unavailable") :
            view.api.translate(view.api.state.default_output ? "Default audio output" : "Use as default audio output")
        icon.name: view.api.state.default_output ? "emblem-ok-symbolic" : "audio-headphones"
        enabled: view.api.state.volume != null && !view.api.state.default_output
        onClicked: view.api.send("output", 1)
    }
    Repeater {
        model: [
            ["one",view.api.translate("Noise Cancellation with One AirPod"),"audio-headphones"],
            ["allowOff",view.api.translate("Allow Off Mode"),"audio-volume-muted"],
            ["personal",view.api.translate("Personalized Volume"),"audio-volume-high"]
        ]
        Toggle {
            api: view.api
            required property var modelData
            objectName: modelData[0]
            visible: view.api.supports(modelData[0])
            text: view.api.label(modelData[0], modelData[1])
            explanation: objectName === "allowOff" ? view.api.offModeWarning : ""
            known: view.api.settings[modelData[0]] !== undefined
            symbol: modelData[2]
            enabledValue: view.api.settings[modelData[0]] === 1
            onChange: v => view.api.send(modelData[0],Number(v))
        }
    }
    Microphone { id: microphone; objectName: "microphone"; api: view.api }
    K.Separator { Layout.fillWidth: true; visible: microphone.visible }
    Toggle {
        api: view.api
        objectName: "pauseLast"
        visible: !view.api.headphones && !!view.api.state.pause
        symbol: "media-playback-pause"
        text: view.api.translate("Pause only when the last AirPod is removed")
        enabledValue: view.api.state.pauseLast ?? false
        onChange: v => view.api.send("pauseLast", Number(v))
    }
    Toggle {
        api: view.api
        objectName: "resume"
        visible: view.api.state.pause ?? false
        symbol: "media-playback-start"
        text: view.api.translate("Resume when worn again")
        enabledValue: view.api.state.resume ?? false
        onChange: v => view.api.send("resume", Number(v))
    }
    Toggle {
        api: view.api
        objectName: "stem"
        visible: view.api.supports("stem")
        symbol: "media-skip-forward"
        text: view.api.translate("Double press for next, triple for previous")
        enabledValue: view.api.state.device?.stem ?? false
        onChange: v => view.api.send("stem", Number(v))
    }
    GridLayout {
        columns: view.width < K.Theme.defaultFont.pixelSize * 20 ? 1 : 2
        Layout.fillWidth: true
        visible: view.api.supports("conversation")
        QQC.Label {
            id: modeTitle
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: view.api.translate("During conversations")
        }
        SettingPicker {
            api: view.api
            Layout.fillWidth: parent.columns === 1
            objectName: "duckMode"
            Accessible.name: modeTitle.text
            implicitContentWidthPolicy: QQC.ComboBox.WidestText
            model: ["Volume cap", "Relative volume", "Pause playback"].map(label => view.api.translate(label))
            reportedIndex: view.duckMode
            onActivated: i => submit("duckMode", i)
        }
    }
    Toggle {
        api: view.api
        objectName: "duckResume"
        visible: view.api.supports("conversation") && view.duckMode === 2
        symbol: "media-playback-start"
        text: view.api.translate("Resume if speech ends within 30 s")
        enabledValue: view.api.state.duckResume ?? false
        onChange: v => view.api.send("duckResume", Number(v))
    }
    GridLayout {
        columns: view.width < K.Theme.defaultFont.pixelSize * 20 ? 1 : 2
        Layout.fillWidth: true
        visible: view.api.supports("conversation") && view.duckMode !== 2
        QQC.Label {
            id: limitTitle
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: view.api.translate(view.duckMode === 1 ? "Share of original volume" : "Volume during conversations")
        }
        SettingPicker {
            api: view.api
            Layout.fillWidth: parent.columns === 1
            objectName: "duck"
            Accessible.name: limitTitle.text
            readonly property var limits: [0,15,25,40,60]
            model: [view.api.translate("Unchanged"),"15%","25%","40%","60%"]
            reportedIndex: limits.indexOf(view.api.state.duck ?? 0)
            displayText: currentIndex < 0 ? view.api.state.duck + "%" : currentText
            onActivated: i => submit("duck", limits[i], i)
        }
    }
    Toggle {
        api: view.api
        objectName: "restore"
        visible: view.api.supports("mode")
        enabled: !!view.api.state.restore || (!!view.api.state.device?.settings?.mode && !view.api.state.pending)
        symbol: "document-revert"
        text: view.api.translate("Restore these settings on reconnect")
        enabledValue: view.api.state.restore ?? false
        onChange: v => view.api.send("restore", Number(v))
    }
    QQC.Label {
        visible: view.api.supports("mode")
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        opacity: 0.8
        text: view.api.translate("Pin the confirmed listening settings for reconnects. While pinned, changes to those settings are temporary. Turn off to clear the snapshot.")
    }
}
