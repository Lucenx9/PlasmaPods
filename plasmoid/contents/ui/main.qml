import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore

PlasmoidItem {
    id: root
    Bridge { id: bridge }
    Plasmoid.status: bridge.ready ? PlasmaCore.Types.ActiveStatus : PlasmaCore.Types.PassiveStatus
    Plasmoid.icon: Qt.resolvedUrl("../images/coppia.svg")
    toolTipTextFormat: Text.PlainText
    toolTipMainText: bridge.state.name || "PlasmaPods"
    toolTipSubText: bridge.ready ? [bridge.translate("L"), bridge.translate("R"), bridge.translate("Case")].map((n, i) => n + " " +
        (bridge.state.device.levels[i] === null ? "—" : bridge.state.device.levels[i] + "%")).join("  ·  ") : bridge.translate("Open PlasmaPods")
    compactRepresentation: MouseArea {
        implicitWidth: 32
        implicitHeight: 32
        Layout.fillHeight: true
        Layout.fillWidth: true
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: root.toolTipMainText
        onClicked: root.expanded = !root.expanded
        Keys.onSpacePressed: root.expanded = !root.expanded
        Kirigami.Icon {
            anchors.centerIn: parent
            width: Math.min(22, parent.width, parent.height)
            height: width
            isMask: true
            color: Kirigami.Theme.textColor
            source: Qt.resolvedUrl("../images/coppia.svg")
            opacity: bridge.ready ? 1 : 0.6
        }
    }
    fullRepresentation: Panel {
        api: bridge
        Layout.minimumWidth: 335
        Layout.minimumHeight: 390
        Layout.preferredWidth: 402
        Layout.preferredHeight: 562
    }
}
