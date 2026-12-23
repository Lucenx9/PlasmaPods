import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC

CommandButton {
    id: button
    required property string title
    property string pairName: ""
    readonly property string caption: pairName ? title + " · " + pairName : title
    implicitWidth: Math.ceil(titleMetrics.advanceWidth) + 48
    Layout.fillWidth: true
    Layout.minimumHeight: Math.max(34, Math.ceil(metrics.height) * text.split("\n").length + 12)
    Accessible.name: caption
    QQC.ToolTip.text: caption
    QQC.ToolTip.visible: !!pairName && (hovered || visualFocus) && text.includes("\n")
    FontMetrics { id: metrics; font: button.font }
    // Unlike a call to advanceWidth(), the property updates when the font changes.
    TextMetrics { id: titleMetrics; font: metrics.font; text: button.title }

    // The desktop style paints its own label and does not wrap it.
    text: {
        const space = width - 48
        if (space <= 0 || (width >= implicitWidth && metrics.advanceWidth(caption) <= space))
            return caption.replace(/&/g, "&&")
        const words = title.split(" ")
        const lines = [words.shift()]
        for (const word of words) {
            const next = lines[lines.length - 1] + " " + word
            if (metrics.advanceWidth(next) <= space) lines[lines.length - 1] = next
            else lines.push(word)
        }
        // Keep the picker number at the end of long duplicate names.
        if (pairName) lines.push(metrics.elidedText(pairName, Qt.ElideMiddle, space))
        return lines.join("\n").replace(/&/g, "&&")
    }
}
