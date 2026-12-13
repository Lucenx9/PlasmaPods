import QtQuick
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore

PlasmoidItem {
    id: root
    Bridge { id: bridge }
    ModeOsd { api: bridge }
    LidPopup { api: bridge }
    Plasmoid.status: bridge.ready ? PlasmaCore.Types.ActiveStatus : PlasmaCore.Types.PassiveStatus
    Plasmoid.icon: Qt.resolvedUrl("../images/coppia.svg")
    Plasmoid.contextualActions: [
        QuickAction { api: bridge; mode: 1; title: "Off" },
        QuickAction { api: bridge; mode: 3; title: "Transparency" },
        QuickAction { api: bridge; mode: 4; title: "Adaptive" },
        QuickAction { api: bridge; mode: 2; title: "Noise Cancellation" },
        QuickAction { api: bridge; mode: 0; title: "Conversation Awareness" }
    ]
    toolTipTextFormat: Text.PlainText
    toolTipMainText: bridge.captureStatus || bridge.state.name || "PlasmaPods"
    toolTipSubText: bridge.ready && bridge.batteryCount ? (bridge.headphones ? [bridge.translate("Headphones")] : [bridge.translate("L"), bridge.translate("R"), bridge.translate("Case")]).map((n, i) => n + " " +
        (bridge.state.device.levels[i] === null ? "—" : bridge.state.device.levels[i] + "%")).join("  ·  ") : bridge.translate("Open PlasmaPods")
    compactRepresentation: PanelButton {
        level: bridge.panelLevel
        capturing: bridge.capturing
        vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
        opacity: bridge.ready ? 1 : 0.6
        Accessible.name: root.toolTipMainText + (!capturing && level >= 0 ? " " + level + "%" : "")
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
    }
}
