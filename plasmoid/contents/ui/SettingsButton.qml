import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC

QQC.Button {
    id: button
    required property string title
    implicitWidth: Math.ceil(metrics.advanceWidth(title)) + 48
    Layout.fillWidth: true
    Layout.minimumHeight: Math.max(34, Math.ceil(metrics.height) * text.split("\n").length + 12)
    Accessible.name: title
    FontMetrics { id: metrics; font: button.font }

    // The desktop style paints its own label and does not wrap it.
    text: {
        const space = width - 48
        if (space <= 0 || width >= implicitWidth) return title
        const words = title.split(" ")
        const lines = [words.shift()]
        for (const word of words) {
            const next = lines[lines.length - 1] + " " + word
            if (metrics.advanceWidth(next) <= space) lines[lines.length - 1] = next
            else lines.push(word)
        }
        return lines.join("\n")
    }
}
