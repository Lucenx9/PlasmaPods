import QtQuick
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore

PlasmoidItem {
    id: root
    Bridge { id: bridge; storeWidget: setup.active }
    // A Polkit prompt can dismiss the popup. Keep the operation with the applet.
    Loader {
        id: setup
        active: Plasmoid.pluginName === "io.github.Lucenx9.PlasmaPods.Store"
        source: "StoreProcess.qml"
        onLoaded: item.api = bridge
    }
    ModeOsd { api: bridge }
    LidPopup { api: bridge; containment: Plasmoid.containment }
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
    toolTipMainText: bridge.tooltipTitle
    toolTipSubText: bridge.batteryTooltip
    compactRepresentation: PanelButton {
        level: bridge.panelLevel
        capturing: bridge.capturing
        micSymbol: bridge.micSymbol
        vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
        scrollEnabled: bridge.ready && bridge.outputChoice.available
        wheelSession: bridge.outputChoice.session
        middleGuard: bridge.panelMiddleGuard
        opacity: bridge.ready ? 1 : 0.6
        Accessible.name: root.toolTipMainText + (!capturing && level >= 0 ? " " + level + "%" : "")
        onClicked: root.expanded = !root.expanded
        onVolumeScrolled: steps => bridge.stepVolume(steps)
        onMiddleClicked: bridge.panelMiddleClick()
    }
    fullRepresentation: Panel {
        id: popup
        api: bridge
        store: setup.active ? (setup.item ?? setup) : null
        Connections {
            target: root
            function onExpandedChanged() {
                if (!root.expanded) popup.preferences = false
                else if (setup.item?.method && !bridge.state.status) setup.item.run("probe")
            }
        }
    }
}
