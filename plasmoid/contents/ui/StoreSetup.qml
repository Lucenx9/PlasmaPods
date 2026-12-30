import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC
import org.kde.kirigami as K

ColumnLayout {
    id: root
    required property Bridge api
    required property var controller
    readonly property string method: controller?.method ?? "error"
    readonly property bool hasManager: ["apt", "dnf", "pacman"].includes(method)
    readonly property bool needsPkexec: method.endsWith("-no-pkexec")
    readonly property bool installable: hasManager || method === "user" || needsPkexec
    readonly property bool busy: !!controller?.running
    readonly property string manager: method.startsWith("pacman") ? "Pacman" : method.split("-")[0].toUpperCase()
    spacing: 10
    Component.onCompleted: if (controller?.run) controller.run("probe")

    K.Icon {
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: 8
        implicitWidth: 48
        implicitHeight: 48
        source: Qt.resolvedUrl("../images/coppia.svg")
        isMask: true
        color: K.Theme.textColor
    }
    K.Heading {
        Layout.fillWidth: true
        level: 2
        text: root.api.translate("Set up PlasmaPods")
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
    }
    QQC.Label {
        Layout.fillWidth: true
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: {
            if (root.needsPkexec) return root.api.translate("To install with %1, install pkexec and reopen the widget. You can install for your account now.").arg(root.manager)
            if (root.installable) return root.api.translate("Install the service to see battery levels and control your AirPods.")
            switch (root.method) {
            case "": return root.api.translate("Checking your system…")
            case "start": return root.api.translate("The service is installed. Start it now and at login.")
            case "existing": return root.api.translate("An existing PlasmaPods installation needs attention. Check the installation guide.")
            case "systemd": return root.api.translate("Setup requires a systemd user session with systemctl and busctl.")
            case "missing": return root.api.translate("Install curl, Python 3 and either gpgv or sqv, then try again.")
            case "unsupported": return root.api.translate("The service requires Linux x86-64 or ARM64.")
            default: return root.api.translate("Setup is unavailable. Check the installation guide.")
            }
        }
    }
    QQC.RadioButton {
        id: system
        objectName: "nativeService"
        Layout.fillWidth: true
        Layout.minimumHeight: 40
        visible: root.hasManager
        enabled: visible && !root.busy
        checked: true
        text: root.api.translate("System package (%1)").arg(root.manager)
        Accessible.description: systemNote.text
        Accessible.onPressAction: if (system.enabled) system.checked = true
        Accessible.onToggleAction: if (system.enabled) system.checked = true
    }
    QQC.Label {
        id: systemNote
        Layout.fillWidth: true
        Layout.leftMargin: system.indicator.width + system.spacing + system.leftPadding
        Layout.topMargin: -8
        wrapMode: Text.Wrap
        visible: root.hasManager
        text: root.method === "pacman"
            ? root.api.translate("Requires administrator approval. Adds the repository and trusts its key system-wide in Pacman.")
            : root.api.translate("Requires administrator approval. Adds the signed PlasmaPods repository for system updates.")
    }
    QQC.RadioButton {
        id: user
        objectName: "userService"
        Layout.fillWidth: true
        Layout.minimumHeight: 40
        visible: root.hasManager
        enabled: visible && !root.busy
        text: root.api.translate("Only for me")
        Accessible.description: userNote.text
        Accessible.onPressAction: if (user.enabled) user.checked = true
        Accessible.onToggleAction: if (user.enabled) user.checked = true
    }
    QQC.Label {
        id: userNote
        Layout.fillWidth: true
        Layout.leftMargin: root.hasManager ? user.indicator.width + user.spacing + user.leftPadding : 0
        Layout.topMargin: root.hasManager ? -8 : 0
        visible: root.installable
        horizontalAlignment: root.hasManager ? Text.AlignLeft : Text.AlignHCenter
        wrapMode: Text.Wrap
        text: root.api.translate("Installs for your account with daily updates. No administrator password required.")
    }
    QQC.Label {
        objectName: "setupError"
        Layout.fillWidth: true
        visible: !!root.controller?.failure && !root.busy
        wrapMode: Text.Wrap
        color: root.controller?.failure === 126 ? K.Theme.textColor : K.Theme.negativeTextColor
        text: {
            if (root.controller?.failure === 126) return root.api.translate("Authorization cancelled.")
            if (root.controller?.failure === 127) return root.api.translate("Administrator authorization failed. Check Polkit or choose Only for me.")
            if (root.controller?.failure === 78) return root.api.translate("The service is installed. Follow the guide to finish setting up DNF updates.")
            if (root.method === "start") return root.api.translate("The service could not start. Try again or check the guide.")
            return root.api.translate("Setup failed. Check your connection and wait for any package updates to finish before retrying.")
        }
    }
    QQC.ProgressBar {
        Layout.fillWidth: true
        visible: root.busy
        indeterminate: visible
        Accessible.name: submit.text
    }
    CommandButton {
        api: root.api
        session: root.api.serviceSession
        id: submit
        target: root.installable ? (root.hasManager && system.checked ? root.method : "user")
                                 : (root.method === "start" ? "start" : "probe")
        objectName: "installService"
        Layout.fillWidth: true
        Layout.minimumHeight: 40
        highlighted: true
        enabled: !root.busy && !!root.controller?.run
        visible: !!root.controller?.run
        text: {
            if (root.busy) return root.controller.running === "probe" ? root.api.translate("Checking your system…")
                : ["start", "connecting"].includes(root.controller.running) ? root.api.translate("Starting…") : root.api.translate("Installing…")
            if (root.method === "start") return root.api.translate("Start service")
            if (!root.installable) return root.api.translate("Retry")
            return root.hasManager && system.checked ? root.api.translate("Install with %1").arg(root.manager)
                                                     : root.api.translate("Install for me")
        }
        onClicked: {
            root.controller.failure = 0
            root.controller.run(submit.target)
        }
    }
    CommandButton {
        api: root.api
        session: root.api.serviceSession
        objectName: "installGuide"
        Layout.fillWidth: true
        Layout.minimumHeight: 40
        flat: true
        visible: !root.busy && (!root.installable || !!root.controller?.failure)
        enabled: visible
        icon.name: "help-contents"
        text: root.api.translate("Installation guide")
        onClicked: Qt.openUrlExternally("https://github.com/Lucenx9/PlasmaPods/blob/main/docs/packaging.md#"
            + (root.controller?.failure === 78 ? "troubleshoot-updates" : "kde-store-widget"))
    }
}
