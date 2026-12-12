import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore

PlasmoidItem {
    id: root
    Bridge { id: bridge }
    Plasmoid.status: bridge.ready ? PlasmaCore.Types.ActiveStatus : PlasmaCore.Types.PassiveStatus
    Plasmoid.icon: Qt.resolvedUrl("../images/coppia.svg")
    toolTipTextFormat: Text.PlainText
    toolTipMainText: bridge.state.name || "PlasmaPods"
    toolTipSubText: bridge.ready && bridge.batteryCount ? (bridge.headphones ? [bridge.translate("Headphones")] : [bridge.translate("L"), bridge.translate("R"), bridge.translate("Case")]).map((n, i) => n + " " +
        (bridge.state.device.levels[i] === null ? "—" : bridge.state.device.levels[i] + "%")).join("  ·  ") : bridge.translate("Open PlasmaPods")
    compactRepresentation: PanelButton {
        vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
        opacity: bridge.ready ? 1 : 0.6
        Accessible.name: root.toolTipMainText
        onClicked: root.expanded = !root.expanded
        Keys.onSpacePressed: root.expanded = !root.expanded
    }
    fullRepresentation: Panel {
        id: popup
        api: bridge
        Connections {
            target: root
            function onExpandedChanged() {
                if (!root.expanded) popup.preferences = false
            }
        }
        Layout.minimumWidth: 335
        Layout.minimumHeight: 390
        Layout.preferredWidth: 402
        Layout.preferredHeight: 562
    }
}
