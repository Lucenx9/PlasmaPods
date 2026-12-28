import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    spacing: 10
    readonly property string updateInterface: api.service + ".Updates"
    property var info: ({})
    property bool starting: false
    property bool failed: false
    property bool retryingStatus: false
    readonly property bool serviceAvailable: !!api.state.status
    onServiceAvailableChanged: if (visible) refresh()
    // A replacement service can answer Wait without a gap in availability.
    Connections {
        target: root.api
        function onRevisionReset() { if (root.visible) root.refresh() }
    }
    property int requestId: 0
    readonly property var update: info.update
    readonly property bool busy: starting || ["checking", "retry"].includes(update?.status)
    readonly property string message: {
        if (failed) return api.translate("Could not check for updates.")
        if (starting) return api.translate("Checking for updates…")
        switch (info.method) {
        case "system": return api.translate("Updates are managed by your package manager.")
        case "source": return api.translate("Rebuild from source to update PlasmaPods.")
        case "demo": return api.translate("Updates are disabled in demo mode.")
        }
        switch (update?.status) {
        case "current": return api.translate("PlasmaPods is up to date.")
        case "updated": return api.storeWidget ? api.translate("Service updated.")
            : api.translate("Updated. Log out and back in to reload the widget.")
        case "paused": return api.translate("Updates are temporarily paused.")
        case "failed": return api.translate("The last update check failed.")
        case "retry": return api.translate("Update check delayed. Will retry automatically.")
        case "checking": return api.translate("Checking for updates…")
        case "idle": return api.translate("No check recorded in this session.")
        }
        return api.translate("Update status unavailable.")
    }

    function refresh(background = false) {
        poll.stop()
        failed = false
        // A click on a stale Check button would invalidate this status request.
        if (!busy && !background) info = {}
        const id = ++requestId
        // The updater can restart the service. Invalidate old replies but keep
        // an ongoing check visible until the new service reports its status.
        if (!serviceAvailable) {
            retryingStatus = false
            return
        }
        api.call("UpdateStatus", [], reply => {
            if (id !== requestId) return
            let next
            try {
                next = JSON.parse(String(reply.value))
            } catch (error) {
                next = {}
            }
            const unavailable = reply.isError || (next?.method === "user" && !next.update)
            if (unavailable && busy && !retryingStatus) {
                retryingStatus = true
                poll.restart()
                return
            }
            retryingStatus = false
            if (background && unavailable && !busy) {
                poll.restart()
                return
            }
            info = next ?? {}
            starting = false
            if (busy || (info.method === "user" && (!info.update || info.update.automatic))) poll.restart()
        }, updateInterface)
    }

    onVisibleChanged: {
        if (visible) {
            refresh()
        } else {
            requestId++
            poll.stop()
            retryingStatus = false
            starting = false
        }
    }
    Timer {
        id: poll
        objectName: "updatePoll"
        interval: !root.busy || root.update?.status === "retry" ? 30000 : 2000
        onTriggered: if (root.visible) root.refresh(true)
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 12
        SymbolIcon {
            objectName: "logo"
            symbol: Qt.resolvedUrl("../images/coppia.svg")
            size: 42
            color: K.Theme.textColor
            Accessible.ignored: true
        }
        ColumnLayout {
            Layout.fillWidth: true
            QQC.Label {
                text: "PlasmaPods"
                font.bold: true
                font.pointSize: K.Theme.defaultFont.pointSize * 1.12
            }
            QQC.Label {
                objectName: "installedVersion"
                text: root.api.translate("Version") + " " + (root.info.version ?? "—")
                textFormat: Text.PlainText
                opacity: 0.8
            }
        }
    }
    K.Separator { Layout.fillWidth: true }
    QQC.Label {
        objectName: "automaticUpdates"
        Layout.fillWidth: true
        visible: !!root.update
        wrapMode: Text.Wrap
        text: root.api.translate(root.update?.automatic ? "Automatic updates enabled" : "Automatic updates disabled")
        font.bold: true
    }
    QQC.Label {
        objectName: "updateStatus"
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        text: root.message
    }
    QQC.Label {
        objectName: "lastCheck"
        Layout.fillWidth: true
        visible: !!root.update?.last && !root.busy
        text: root.api.translate("Last check") + " · " + (root.update?.last ?? "")
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        opacity: 0.8
    }
    CommandButton {
        objectName: "checkUpdates"
        api: root.api
        // Updates belong to the service, not to the selected pair. A lower revision hides the button.
        session: root.serviceAvailable ? 1 : 0
        Layout.fillWidth: true
        Layout.minimumHeight: 38
        icon.name: "view-refresh"
        visible: root.info.method === "user"
        enabled: visible && !root.busy
        text: root.api.translate("Check for updates")
        onClicked: {
            poll.stop()
            root.starting = true
            root.failed = false
            const id = ++root.requestId
            root.api.call("CheckUpdates", [], reply => {
                if (id !== root.requestId) return
                if (reply.isError) {
                    root.failed = true
                    root.starting = false
                    if (root.update?.automatic) poll.restart()
                } else {
                    poll.restart()
                }
            }, root.updateInterface)
        }
    }
}
