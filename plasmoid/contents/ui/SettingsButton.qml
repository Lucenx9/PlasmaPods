import QtQuick
import QtQuick.Layouts

CommandButton {
    id: button
    required property string title
    property int minimumButtonHeight: 34
    implicitWidth: Math.ceil(titleMetrics.advanceWidth) + 48
    Layout.fillWidth: true
    Layout.minimumHeight: Math.max(minimumButtonHeight, Math.ceil(metrics.height) * text.split("\n").length + 12)
    Accessible.name: title
    FontMetrics { id: metrics; font: button.font }
    // Unlike a call to advanceWidth(), the property updates when the font changes.
    TextMetrics { id: titleMetrics; font: metrics.font; text: button.title }

    // The desktop style paints its own label and does not wrap it.
    text: {
        const space = width - 48
        if (space <= 0 || width >= implicitWidth)
            return title.replace(/&/g, "&&")
        const words = title.split(" ")
        const lines = [words.shift()]
        for (const word of words) {
            const next = lines[lines.length - 1] + " " + word
            if (metrics.advanceWidth(next) <= space) lines[lines.length - 1] = next
            else lines.push(word)
        }
        return lines.join("\n").replace(/&/g, "&&")
    }
}
