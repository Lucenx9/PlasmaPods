import QtQuick
import org.kde.plasma.core as PlasmaCore

PlasmaCore.Action {
    id: action
    required property Bridge api
    required property int mode
    required property string title
    readonly property bool conversation: mode === 0
    readonly property bool selected: conversation ? api.settings.conversation === 1 : api.settings.mode === mode
    text: api.translate(title)
    priority: PlasmaCore.Action.LowPriority
    visible: api.ready && api.supports(conversation ? "conversation" : mode === 4 ? "level" : "mode")
    enabled: visible && (conversation || (!api.state.pending && (api.state.modes ?? []).includes(mode)))
    checkable: true
    checked: selected
    onTriggered: {
        if (!enabled) return
        if (conversation) api.send("conversation", selected ? 0 : 1)
        else if (!selected) api.send("mode", mode)
        checked = Qt.binding(() => action.selected)
    }
}
