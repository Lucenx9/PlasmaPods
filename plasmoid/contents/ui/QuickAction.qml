import QtQuick
import org.kde.plasma.core as PlasmaCore

PlasmaCore.Action {
    id: action
    required property Bridge api
    required property int mode
    required property string title
    readonly property bool conversation: mode === 0
    readonly property bool selected: conversation ? api.conversation.value : api.listeningMode === mode
    // Label a fallback or sent choice as the panel does.
    text: conversation ? api.label("conversation", api.translate(title), api.conversation.awaitingReport)
        : api.translate(title)
    priority: PlasmaCore.Action.LowPriority
    visible: api.ready && api.supports(conversation ? "conversation" : mode === 4 ? "level" : "mode")
    enabled: visible && (conversation || (!api.modePending && (api.state.modes ?? []).includes(mode)))
    checkable: true
    checked: selected
    onTriggered: {
        if (!enabled) return
        if (conversation) api.conversation.submit(!selected)
        else if (!selected || api.modeChoice.pending?.state === "unconfirmed") api.modeChoice.select(mode)
        action.checked = Qt.binding(() => action.selected)
    }
}
