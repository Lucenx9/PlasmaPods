import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import QtQuick.Templates as T
import org.kde.kirigami as K

Item {
    id: panel
    required property Bridge api
    property var store: null
    property bool preferences: false
    readonly property var state: api.state
    readonly property var device: state.device
    readonly property bool ready: api.ready
    readonly property bool showOfflinePairs: ["offline","unavailable","multiple"].includes(state.status) && !!state.pairs?.length
    readonly property string title: state.name || "PlasmaPods"
    readonly property string sub: [
        state.demo ? "Demo" : "", placement(),
        api.multiple && output.available && state.default_output ? api.translate("Default output") : "",
        state.codec
    ].filter(Boolean).join(" · ")
    function placement() {
        const pair = device?.positions
        if (!pair || api.headphones) return api.translate("Connected")
        const worn = pair.filter(n => n === "inEar").length
        const stored = pair.filter(n => n === "inCase").length
        if (worn === 2) return api.translate("Both in ear")
        if (stored === 2) return api.translate("Both in case")
        if (worn && stored) return api.translate("One in ear, one in case")
        if (worn) return api.translate("One in ear")
        if (stored) return api.translate("One in case")
        return api.translate(pair.includes("outOfEar") ? "Not worn" : "Connected")
    }
    implicitWidth: 402
    // Measure optional rows after construction to avoid an implicitHeight binding loop.
    property real extraHeight: 0
    Component.onCompleted: extraHeight = Qt.binding(() =>
        (setupMessage.visible ? setupMessage.implicitHeight + content.spacing : 0) +
        (micRow.visible ? micRow.implicitHeight + content.spacing : 0))
    implicitHeight: Math.min(562 + extraHeight, Math.ceil(contentHeight))
    Layout.minimumWidth: 335
    Layout.minimumHeight: implicitHeight
    Layout.maximumHeight: preferences ? Math.ceil(contentHeight) : implicitHeight
    Layout.preferredWidth: implicitWidth
    Layout.preferredHeight: implicitHeight
    property alias contentY: viewport.contentY
    readonly property alias contentItem: viewport.contentItem
    readonly property alias moving: viewport.moving
    readonly property real contentHeight: viewport.y + viewport.contentHeight
    clip: true
    Window.onActiveFocusItemChanged: if (visible) Qt.callLater(revealFocus)
    // Returning from a short page can resize the layout after focus has moved.
    onContentHeightChanged: if (visible) Qt.callLater(revealFocus)
    // On the desktop, the window can also hold other widgets.
    readonly property Item focusItem: {
        let ancestor = Window.activeFocusItem
        while (ancestor && ancestor !== panel) ancestor = ancestor.parent
        return ancestor ? Window.activeFocusItem : null
    }
    function panelFocus() { return focusItem?.visualFocus ? focusItem : null }
    function isRepeat(event) { return event.isAutoRepeat }
    function dropRepeat(event) { if (event.key === Qt.Key_Space && isRepeat(event)) event.accepted = true }
    // Qt Quick clicks a button each time a held Space repeats.
    Connections {
        target: panel.focusItem instanceof T.AbstractButton ? panel.focusItem.Keys : null
        function onPressed(event) { panel.dropRepeat(event) }
        function onReleased(event) { panel.dropRepeat(event) }
    }
    function revealFocus() {
        const limit = viewport.contentHeight - viewport.height
        if (limit <= 0) return
        const item = panelFocus()
        if (!item?.visible || (preferences && (item === backButton || item === stopButton))) return
        const top = item.mapToItem(contentItem, 0, 0).y
        const bottom = top + item.height
        if (top < contentY) contentY = Math.max(0, top - 4)
        else if (bottom > contentY + viewport.height)
            contentY = Math.min(limit, bottom - viewport.height + 4)
    }
    function finishSetup() {
        // The button that was pressed goes away with the setup.
        const keyboard = !!panelFocus()
        setupOffer.submit(0)
        preferences = false
        if (keyboard) backButton.forceActiveFocus(Qt.TabFocusReason)
    }
    Connections {
        target: panel.api
        // The new service may not offer setup.
        function onRevisionReset() { if (settingsView.setup) panel.preferences = false }
    }
    onPreferencesChanged: contentY = 0
    // Updates belong to the application and stay open across a service restart.
    onReadyChanged: if (!ready && settingsView.page !== "Updates") preferences = false
    // Keep the same title and actions in tab order, outside the scrolling settings.
    Item {
        id: fixedHeader
        x: content.x; y: 16
        width: content.width
        height: header.height + content.spacing
        K.Separator {
            visible: panel.preferences && panel.contentY > 0
            width: parent.width
            y: header.height + Math.floor(content.spacing / 2)
        }
    }
    Flickable {
        id: viewport
        y: panel.preferences ? fixedHeader.y + fixedHeader.height : 0
        width: panel.width
        height: Math.max(0, panel.height - y)
        contentWidth: width
        contentHeight: content.y + content.implicitHeight + 16
        boundsBehavior: Flickable.StopAtBounds
        QQC.ScrollBar.vertical: QQC.ScrollBar { id: scrollBar }
        clip: true
    }
    ColumnLayout {
        id: content
        parent: viewport.contentItem
        x: 16; y: panel.preferences ? 0 : 16
        // Leave the desktop style's scrollbar clear of the controls along the right edge.
        width: panel.width - 32 - (panel.preferences || panel.showOfflinePairs ? Math.max(0, scrollBar.implicitWidth - 10) : 0)
        // Plasma's shared tray can allocate a taller page than the standalone popup.
        height: panel.ready && !panel.preferences ? Math.max(implicitHeight, panel.height - 32) : implicitHeight
        spacing: 9
        Item {
            id: scrollingHeader
            visible: panel.ready && !panel.preferences
            Layout.fillWidth: true
            Layout.preferredHeight: header.height
        }
        RowLayout {
            id: header
            parent: panel.preferences ? fixedHeader : scrollingHeader
            visible: panel.ready || panel.preferences
            enabled: visible
            width: content.width
            height: Math.max(40, implicitHeight)
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 3
                PairPicker {
                    api: panel.api
                    visible: panel.api.multiple && !panel.preferences
                    Layout.fillWidth: true
                    // Start the flat title where the status line and sections start.
                    Layout.leftMargin: -title.anchors.leftMargin
                }
                QQC.Label {
                    visible: panel.preferences || !panel.api.multiple
                    Layout.fillWidth: true
                    font.pixelSize: 17; font.bold: true
                    text: panel.preferences ? settingsView.title : panel.title
                    textFormat: Text.PlainText
                    wrapMode: panel.preferences ? Text.Wrap : Text.NoWrap
                    elide: Text.ElideRight
                }
                RowLayout {
                    visible: !panel.preferences
                    Rectangle { implicitWidth: 7; implicitHeight: 7; radius: 4; color: K.Theme.positiveTextColor }
                    QQC.Label {
                        objectName: "connectionStatus"
                        text: panel.sub
                        font.pixelSize: 12
                        opacity: 0.85
                        Layout.fillWidth: true
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                    }
                }
            }
            QQC.ToolButton {
                id: stopButton
                PairPressGuard { api: panel.api; button: stopButton }
                objectName: "settingsStopMic"
                visible: panel.preferences && panel.api.micEnabled
                enabled: visible
                onVisualFocusChanged: if (visualFocus && !panel.preferences) panel.contentY = 0
                Layout.minimumWidth: 32
                Layout.minimumHeight: 32
                icon.name: panel.api.micSymbol
                icon.color: panel.api.capturing ? K.Theme.negativeTextColor : K.Theme.textColor
                Accessible.role: Accessible.Button
                Accessible.onPressAction: if (visible && enabled) clicked()
                Accessible.name: turnOffHD.Accessible.name
                Accessible.description: turnOffHD.Accessible.description
                QQC.ToolTip.text: turnOffHD.text
                QQC.ToolTip.delay: K.Units.toolTipDelay
                QQC.ToolTip.visible: visible && enabled && (hovered || visualFocus)
                onClicked: panel.api.stopMicrophone()
            }
            QQC.ToolButton {
                id: backButton
                objectName: "preferences"
                onVisualFocusChanged: if (visualFocus && !panel.preferences) panel.contentY = 0
                Layout.minimumWidth: 32
                Layout.minimumHeight: 32
                icon.name: panel.preferences ? "go-previous" : "configure"
                Accessible.name: panel.preferences ? panel.api.translate("Back") : panel.api.translate("AirPods Settings")
                QQC.ToolTip.text: Accessible.name
                QQC.ToolTip.delay: K.Units.toolTipDelay
                // Refresh the shared tooltip if the action changes during the delay.
                QQC.ToolTip.visible: visible && enabled && (hovered || visualFocus) && QQC.ToolTip.text.length > 0
                onClicked: {
                    if (!panel.ready) {
                        const keyboard = visualFocus
                        panel.preferences = false
                        if (keyboard && offlineUpdates.visible) offlineUpdates.forceActiveFocus(Qt.BacktabFocusReason)
                    } else if (settingsView.page && !settingsView.setup) {
                        const entry = settingsView.previousEntry
                        settingsView.page = ""
                        if (visualFocus && entry?.visible) entry.forceActiveFocus(Qt.BacktabFocusReason)
                    } else {
                        // Moving the header between parents clears Qt's keyboard focus reason.
                        const reason = focusReason
                        panel.preferences = !panel.preferences
                        focusReason = reason
                    }
                }
            }
        }
        GridLayout {
            id: micRow
            visible: !panel.preferences && panel.api.micEnabled
            enabled: visible
            Layout.fillWidth: true
            Layout.fillHeight: false
            columns: width < micStatus.font.pixelSize * 20 ? 2 : 3
            columnSpacing: K.Units.smallSpacing * 2
            SymbolIcon {
                symbol: panel.api.micSymbol
                size: 22
                color: panel.api.capturing ? K.Theme.negativeTextColor : K.Theme.textColor
                Accessible.ignored: true
            }
            QQC.Label {
                id: micStatus
                objectName: "panelMicStatus"
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: panel.api.micStatus
            }
            CommandButton {
                id: turnOffHD
                objectName: "stopMic"
                api: panel.api
                Layout.columnSpan: micRow.columns === 2 ? 2 : 1
                Layout.fillWidth: micRow.columns === 2
                Layout.minimumHeight: 40
                text: panel.api.translate("Turn off HD")
                Accessible.role: Accessible.Button
                Accessible.name: panel.api.translate("HD microphone") + " · " + text
                Accessible.description: panel.api.micStatus + "\n" + QQC.ToolTip.text
                Accessible.onPressAction: if (visible && enabled) clicked()
                QQC.ToolTip.text: panel.state.rememberedHD && !panel.state.hdMicTrial
                    ? panel.api.translate("Removes the HD input and turns off automatic activation for these AirPods.")
                    : panel.api.translate("Removes the HD input.")
                QQC.ToolTip.delay: K.Units.toolTipDelay
                QQC.ToolTip.visible: visible && enabled && (hovered || visualFocus)
                onClicked: panel.api.stopMicrophone()
            }
        }
        QQC.Label {
            objectName: "commandError"
            Accessible.role: Accessible.AlertMessage
            Accessible.name: text
            text: {
                const warning = panel.api.errorMessage(panel.state.error)
                const failure = panel.api.failure
                const unsaved = panel.state.error === "Could not save settings" || panel.state.error === "Device unavailable"
                if (unsaved && failure && warning !== failure) return warning + "\n" + failure
                return failure || warning
            }
            color: K.Theme.negativeTextColor
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            Layout.fillWidth: true
            visible: text.length > 0
        }
        K.InlineMessage {
            objectName: "dnfWarning"
            Layout.fillWidth: true
            // Closing the message sets visible to false. Keep listening for a new install.
            Binding on visible { value: !!panel.store?.updatesIncomplete && !!panel.state.status }
            type: K.MessageType.Warning
            showCloseButton: true
            text: panel.api.translate("The service is installed. Follow the guide to finish setting up DNF updates.")
            actions: K.Action {
                text: panel.api.translate("Installation guide")
                icon.name: "help-contents"
                onTriggered: Qt.openUrlExternally("https://github.com/Lucenx9/PlasmaPods/blob/main/docs/packaging.md#troubleshoot-updates")
            }
        }
        // An invitation leaves the battery levels and controls in view. A full page would hide them.
        ColumnLayout {
            id: setupMessage
            objectName: "setupOffer"
            Layout.fillWidth: true
            Layout.fillHeight: false
            visible: panel.ready && !panel.preferences && !!panel.device?.model && !!setupOffer.value
            enabled: visible
            spacing: 6
            // Every pair shares this answer, so only a new service discards it.
            SettingRequest { id: setupOffer; api: panel.api; setting: "setup" }
            K.InlineMessage {
                Layout.fillWidth: true
                visible: true
                text: panel.api.translate("Choose how these AirPods work with Plasma.")
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                CommandButton {
                    objectName: "openSetup"
                    api: panel.api
                    text: panel.api.translate("Set up")
                    icon.name: "configure"
                    onClicked: {
                        const keyboard = visualFocus
                        settingsView.page = "Setup"
                        panel.preferences = true
                        if (keyboard) backButton.forceActiveFocus(Qt.TabFocusReason)
                    }
                }
                CommandButton {
                    objectName: "declineSetup"
                    api: panel.api
                    text: panel.api.translate("No thanks")
                    icon.name: "dialog-cancel"
                    onClicked: panel.finishSetup()
                }
            }
        }
        ColumnLayout {
            visible: panel.ready && !panel.preferences
            enabled: visible
            Layout.fillHeight: true
            spacing: 13
            RowLayout {
                Layout.fillWidth: true
                visible: panel.api.batteryCount > 0
                Layout.fillHeight: true
                Layout.topMargin: 7
                Layout.bottomMargin: 8
                Repeater {
                    model: panel.api.batteryCount
                    Item {
                        id: column
                        required property int index
                        Layout.fillWidth: true
                        Layout.preferredWidth: 100
                        Layout.fillHeight: true
                        implicitHeight: gauge.implicitHeight
                        Charge {
                            id: gauge
                            api: panel.api
                            objectName: "gauge" + column.index
                            slot: column.index
                            device: panel.device
                            anchors.centerIn: parent
                            width: column.width
                            height: Math.min(column.height, implicitHeight + extraRingSpace)
                        }
                    }
                }
            }
            Listening {
                api: panel.api
                visible: panel.api.supports("mode")
                Layout.fillWidth: true
                Layout.fillHeight: false
            }
            K.Separator { Layout.fillWidth: true }
            // The switches form one list, so they sit closer than the sections around them.
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: false
                spacing: 2
                Toggle {
                    api: panel.api
                    symbol: Qt.resolvedUrl("../images/talk.svg")
                    objectName: "conversation"
                    visible: panel.api.supports("conversation")
                    enabled: visible
                    text: panel.api.conversation.label
                    known: panel.api.conversation.value !== undefined
                    fallback: panel.api.conversation.fallback
                    enabledValue: !!panel.api.conversation.value
                    onChange: v => panel.api.conversation.select(Number(v))
                }
                Toggle {
                    api: panel.api
                    objectName: "pause"
                    symbol: Qt.resolvedUrl("../images/ear.svg")
                    text: panel.api.translate("Auto Pause")
                    enabledValue: panel.api.autoPause.value
                    onChange: v => panel.api.autoPause.submit(v)
                }
            }
            K.Separator { Layout.fillWidth: true }
            RowLayout {
                id: output
                Layout.fillHeight: false
                // The output can disappear while the same pair stays connected.
                readonly property bool available: panel.state.volume != null
                readonly property int session: available ? panel.api.pickerSession : -1
                enabled: available
                QQC.ToolButton {
                    id: muteButton
                    PairPressGuard { api: panel.api; button: muteButton; target: output.session + ":" + mute.value }
                    objectName: "mute"
                    enabled: panel.state.muted != null
                    ChoiceDraft {
                        id: mute
                        api: panel.api
                        setting: "mute"
                        session: output.session
                        readonly property bool value: draft ?? panel.state.muted ?? false
                    }
                    icon.name: mute.value ? "audio-volume-muted" : "audio-volume-high"
                    Accessible.name: mute.value ? panel.api.translate("Unmute") : panel.api.translate("Mute")
                    QQC.ToolTip.text: Accessible.name
                    QQC.ToolTip.delay: K.Units.toolTipDelay
                    QQC.ToolTip.visible: visible && enabled && (hovered || visualFocus) && QQC.ToolTip.text.length > 0
                    onClicked: mute.select(Number(!mute.value))
                }
                ChoiceDraft {
                    id: volume
                    api: panel.api
                    setting: "volume"
                    session: output.session
                }
                PairSlider {
                    id: volumeSlider
                    objectName: "volume"
                    Layout.fillWidth: true
                    api: panel.api
                    targetValue: volume.draft ?? panel.state.volume ?? 0
                    Accessible.name: panel.api.translate("AirPods volume")
                    available: output.available
                    inputSession: output.session
                    inFlight: volume.inFlight.length
                    onSelected: amount => volume.select(amount)
                }
                QQC.Label {
                    id: volumeLabel
                    objectName: "volumeLabel"
                    // Reserve the widest reading so the slider keeps its length as the volume changes.
                    Layout.minimumWidth: Math.ceil(widestVolume.advanceWidth)
                    horizontalAlignment: Text.AlignRight
                    text: !output.available ? panel.api.translate("Output unavailable")
                        : Math.round(volumeSlider.canceled ? volumeSlider.targetValue : volumeSlider.value) + "%"
                    TextMetrics { id: widestVolume; font: volumeLabel.font; text: "100%" }
                }
            }
        }
        Preferences {
            id: settingsView
            visible: panel.preferences
            enabled: visible
            api: panel.api
            Layout.fillWidth: true
            property Item previousEntry
            onSetupFinished: panel.finishSetup()
            onPageChanged: {
                panel.contentY = 0
                const item = panel.panelFocus()
                previousEntry = page && item instanceof QQC.ItemDelegate ? item : null
                if (previousEntry) backButton.forceActiveFocus(Qt.TabFocusReason)
            }
        }
        Loader {
            id: onboarding
            active: !!panel.store && !panel.state.status && !panel.preferences
            visible: active
            Layout.fillWidth: true
            sourceComponent: StoreSetup { api: panel.api; controller: panel.store }
        }
        ColumnLayout {
            objectName: "offlinePage"
            visible: !panel.ready && !panel.preferences && !onboarding.active
            enabled: visible
            Layout.fillWidth: true
            Layout.topMargin: panel.showOfflinePairs ? 0 : 35
            spacing: panel.showOfflinePairs ? 10 : 16
            SymbolIcon {
                visible: !panel.showOfflinePairs
                symbol: Qt.resolvedUrl("../images/coppia.svg")
                size: 64
                color: K.Theme.textColor
                Layout.alignment: Qt.AlignHCenter
                Accessible.ignored: true
            }
            QQC.Label {
                objectName: "offlineTitle"
                text: panel.showOfflinePairs && panel.state.status !== "unavailable"
                    ? panel.api.translate("AirPods disconnected") : panel.title
                textFormat: Text.PlainText
                font.bold: true
                font.pointSize: K.Theme.defaultFont.pointSize * (panel.showOfflinePairs ? 1.15 : 1)
                Layout.fillWidth: true
                horizontalAlignment: panel.showOfflinePairs ? Text.AlignLeft : Text.AlignHCenter
                elide: Text.ElideMiddle
            }
            QQC.Label {
                Layout.fillWidth: true
                visible: !panel.showOfflinePairs || panel.state.status === "unavailable"
                horizontalAlignment: panel.showOfflinePairs ? Text.AlignLeft : Text.AlignHCenter
                wrapMode: Text.Wrap
                text: ({
                    starting:panel.api.translate("Starting…"), sync:panel.api.translate("Connecting to AirPods…"),
                    offline:panel.api.translate("AirPods disconnected."),
                    multiple:panel.api.translate("Select a pair to connect."),
                    unpaired:panel.api.translate("Pair your AirPods in Plasma’s Bluetooth settings."),
                    radio:panel.api.translate("Bluetooth unavailable. Check your adapter in Plasma settings."),
                    unavailable:panel.api.translate("AirPods controls unavailable. Retrying…")
                })[panel.state.status] ?? panel.api.translate("Start the plasmapods user service.")
            }
            Loader {
                active: !panel.showOfflinePairs && !panel.ready && Object.keys(panel.state.nearby ?? {}).length > 0
                visible: active
                Layout.fillWidth: true
                sourceComponent: NearbyReadings { api: panel.api }
            }
            OfflinePairs {
                api: panel.api
                visible: panel.showOfflinePairs
                enabled: visible
                Layout.fillWidth: true
            }
            CommandButton {
                objectName: "reconnect"
                api: panel.api
                target: command + ":" + api.current
                readonly property string command: panel.state.status === "offline" ? "connect" : "refresh"
                Layout.fillWidth: true
                Layout.minimumHeight: 34
                icon.name: command === "connect" ? "network-connect" : "view-refresh"
                visible: !panel.showOfflinePairs && ["offline","unpaired","radio","unavailable"].includes(panel.state.status)
                enabled: visible
                text: command === "connect" ? panel.api.translate("Connect") : panel.api.translate("Retry")
                onClicked: panel.api.send(command, 1)
            }
            K.Separator { visible: panel.showOfflinePairs; Layout.fillWidth: true }
            // Pair actions come first. Language and updates are app settings.
            LanguagePicker {
                api: panel.api
                visible: ["offline","unpaired","radio","unavailable","multiple"].includes(panel.state.status)
                enabled: visible
                Layout.alignment: Qt.AlignHCenter
            }
            SettingsButton {
                id: offlineUpdates
                objectName: "offlineUpdates"
                api: panel.api
                visible: ["offline","unpaired","radio","unavailable","multiple"].includes(panel.state.status)
                enabled: visible
                Layout.alignment: Qt.AlignHCenter
                Layout.maximumWidth: implicitWidth
                flat: panel.showOfflinePairs
                title: panel.api.translate("About and updates")
                icon.name: "system-software-update"
                onClicked: {
                    const keyboard = visualFocus
                    settingsView.page = "Updates"
                    panel.preferences = true
                    if (keyboard) backButton.forceActiveFocus(Qt.TabFocusReason)
                }
            }
        }
    }
}
