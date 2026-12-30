pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls as QQC
import QtQuick.Layouts
import org.kde.kirigami as K
import "batterytext.js" as BatteryText

QQC.Control {
    id: chart
    objectName: "historyChart"
    required property Bridge api
    required property var samples
    required property var parts
    readonly property var colors: BatteryText.luminance(K.Theme.backgroundColor) < 0.3
        ? ["#58bdff", "#ffb254", "#c4a4f5"] : ["#006eac", "#ad4e00", "#7351a6"]
    readonly property string dateFormat: api.translate("MM/dd")
    readonly property var current: samples[value]
    readonly property date stamp: new Date((current?.at ?? 0) * 1000)
    function reading(i) {
        const level = current?.levels[i]
        return level == null ? "—" : level + "%"
    }

    // Use elapsed time within a run. Across pauses, use one slot per sample
    // so an overnight gap cannot squeeze all the readings into a few pixels.
    function gap(i) {
        if (i <= 0 || i >= samples.length) return true
        const elapsed = samples[i].at - samples[i - 1].at
        return elapsed <= 0 || elapsed > 15 * 60
    }
    readonly property bool broken: samples.some((sample, i) => i > 0 && gap(i))
    function fraction(i) {
        if (!samples[i] || maximumValue <= 0) return 0
        if (broken) return i / maximumValue
        return (samples[i].at - samples[0].at) / (samples[maximumValue].at - samples[0].at)
    }

    property bool previewing: false
    property var pin: null
    // A clock correction can repeat a timestamp. Prefer its original slot
    // until the 48-reading window moves past it.
    readonly property int pinned: {
        if (!pin) return -1
        for (let i = Math.min(pin.index, maximumValue); i >= 0; --i)
            if (samples[i]?.at === pin.at && samples[i].levels.every((v, k) => v === pin.levels[k])) return i
        return -1
    }
    readonly property int selected: previewing ? pointer.nearest()
        : pinned >= 0 ? pinned : maximumValue
    readonly property int minimumValue: 0
    readonly property int maximumValue: Math.max(0, samples.length - 1)
    readonly property int stepSize: 1
    property int value
    Binding on value { value: chart.selected }
    // AT-SPI can write the value directly as well as invoke the step actions.
    onValueChanged: if (value !== selected) {
        select(value)
        value = selected
    }
    function select(i, followLatest = i >= maximumValue) {
        previewing = false
        const index = Math.max(0, i)
        pin = followLatest ? null : {index, at: samples[index].at, levels: samples[index].levels}
    }
    Connections {
        target: chart.api
        function onPickerSessionChanged() {
            pointer.start = -1
            chart.select(chart.maximumValue)
        }
    }

    padding: 0
    implicitHeight: contentItem.implicitHeight
    // Qt cannot drop Tab focus while the chart is the active focus item.
    onMaximumValueChanged: if (!maximumValue) focus = false
    focusPolicy: maximumValue || activeFocus ? Qt.StrongFocus : Qt.NoFocus
    Accessible.role: maximumValue ? Accessible.Slider : Accessible.StaticText
    Accessible.name: api.translate("Battery history")
    Accessible.description: Qt.formatDateTime(stamp, dateFormat + " hh:mm") + ", " +
        parts.map((name, i) => name + " " + reading(i)).join(", ")
    Accessible.onIncreaseAction: select(value + 1)
    Accessible.onDecreaseAction: select(value - 1)
    Keys.onLeftPressed: select(value - 1)
    Keys.onDownPressed: select(value - 1)
    Keys.onRightPressed: select(value + 1)
    Keys.onUpPressed: select(value + 1)
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Home || event.key === Qt.Key_End) {
            select(event.key === Qt.Key_Home ? 0 : maximumValue)
            event.accepted = true
        }
    }
    Keys.onEscapePressed: event => {
        event.accepted = pinned >= 0
        select(maximumValue)
    }
    background: Rectangle {
        color: "transparent"
        radius: 5
        border.width: chart.visualFocus ? 2 : 0
        border.color: K.Theme.highlightColor
    }

    component Marker: Rectangle {
        required property int slot
        width: 8
        height: width
        radius: slot === 0 ? width / 2 : 0
        rotation: slot === 1 ? 45 : 0
        color: chart.colors[slot]
    }

    contentItem: ColumnLayout {
        spacing: 9
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            ColumnLayout {
                spacing: 2
                QQC.Label { text: Qt.formatDate(chart.stamp, chart.dateFormat); font.pixelSize: 12 }
                QQC.Label { text: Qt.formatTime(chart.stamp, "hh:mm"); font.pixelSize: 14; font.bold: true }
            }
            Repeater {
                model: chart.parts
                ColumnLayout {
                    id: cell
                    required property int index
                    required property string modelData
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    spacing: 2
                    QQC.Label {
                        Layout.fillWidth: true
                        text: cell.modelData
                        font.pixelSize: 12
                        horizontalAlignment: Text.AlignHCenter
                        Marker {
                            slot: cell.index
                            x: (parent.width - parent.contentWidth) / 2 - 12
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }
                    QQC.Label {
                        objectName: "historyLevel" + cell.index
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        text: chart.reading(cell.index)
                        font.pixelSize: 18
                        font.bold: true
                    }
                }
            }
        }
        Item {
            visible: chart.maximumValue > 0
            Layout.fillWidth: true
            implicitHeight: 176
            Item {
                id: plot
                objectName: "historyPlot"
                x: 40
                y: 14
                width: parent.width - x - 16
                height: parent.height - 40

                Repeater {
                    model: 5
                    Rectangle {
                        required property int index
                        y: Math.round(plot.height * index / 4)
                        width: plot.width
                        height: 1
                        color: Qt.alpha(K.Theme.textColor, 0.15)
                        QQC.Label {
                            anchors.right: parent.left
                            anchors.rightMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            font.pixelSize: 11
                            opacity: 0.8
                            text: (100 - parent.index * 25) + "%"
                        }
                    }
                }
                Repeater {
                    id: ticks
                    model: chart.broken || chart.maximumValue < 4 ? 2 : 5
                    QQC.Label {
                        required property int index
                        readonly property real pos: index / (ticks.count - 1)
                        readonly property real first: chart.samples[0]?.at ?? 0
                        readonly property real last: chart.samples[chart.maximumValue]?.at ?? 0
                        text: Qt.formatDateTime(new Date((first + pos * (last - first)) * 1000),
                            chart.broken ? chart.dateFormat + " hh:mm" : "hh:mm")
                        x: pos * plot.width - (chart.broken ? pos : 0.5) * width
                        y: plot.height + 5
                        font.pixelSize: 11
                        opacity: 0.8
                    }
                }

                Canvas {
                    id: traces
                    anchors.fill: parent
                    anchors.margins: -4
                    property var rows: chart.samples
                    property var inks: chart.colors
                    readonly property int partCount: chart.parts.length
                    property var paintedRows
                    // Each service snapshot decodes fresh arrays, even between readings.
                    onRowsChanged: {
                        const before = paintedRows
                        const next = rows
                        if (!before || next.length !== before.length) return requestPaint()
                        const count = partCount
                        for (let i = next.length - 1; i >= 0; --i) {
                            const row = next[i]
                            const previous = before[i]
                            if (row.at !== previous.at) return requestPaint()
                            for (let k = 0; k < count; ++k)
                                if (row.levels[k] !== previous.levels[k]) return requestPaint()
                        }
                    }
                    onPartCountChanged: requestPaint()
                    onInksChanged: requestPaint()
                    onWidthChanged: requestPaint()
                    onHeightChanged: requestPaint()
                    onPaint: {
                        const ctx = getContext("2d")
                        ctx.clearRect(0, 0, width, height)
                        ctx.lineJoin = ctx.lineCap = "round"
                        paintedRows = rows
                        for (let k = 0; k < partCount; ++k) {
                            ctx.strokeStyle = ctx.fillStyle = inks[k]
                            ctx.lineWidth = k === 2 ? 2 : 2.4
                            ctx.beginPath()
                            for (let i = 0; i < rows.length; i++) {
                                const level = rows[i].levels[k]
                                if (level == null) continue
                                const x = 4 + chart.fraction(i) * plot.width
                                const y = 4 + (1 - level / 100) * plot.height
                                if (chart.gap(i) || rows[i - 1].levels[k] == null) {
                                    ctx.moveTo(x, y)
                                    if (chart.gap(i + 1) || rows[i + 1].levels[k] == null)
                                        ctx.fillRect(x - 2, y - 2, 4, 4)
                                } else ctx.lineTo(x, y)
                            }
                            ctx.stroke()
                        }
                    }
                }
                Rectangle {
                    visible: chart.value !== chart.maximumValue
                    x: chart.fraction(chart.value) * plot.width
                    height: plot.height
                    width: 1
                    color: Qt.alpha(K.Theme.textColor, 0.45)
                }
                Repeater {
                    model: chart.parts.length
                    Marker {
                        required property int index
                        slot: index
                        readonly property var levels: chart.current?.levels ?? []
                        readonly property var level: levels[index]
                        visible: level != null
                        width: {
                            const size = 9
                            const overlaps = levels.some((v, i) => i !== index && v != null
                                && Math.abs(v - level) * plot.height / 100 < size)
                            return overlaps ? [18, 11, 6][index] : size
                        }
                        x: chart.fraction(chart.value) * plot.width - width / 2
                        y: (1 - (level ?? 0) / 100) * plot.height - height / 2
                        border.width: 1
                        border.color: K.Theme.backgroundColor
                    }
                }
                MouseArea {
                    id: pointer
                    anchors.fill: parent
                    anchors.margins: -10
                    hoverEnabled: true
                    cursorShape: Qt.CrossCursor
                    property int start: -1
                    // Reuse boundaries during a preview without rebuilding them on idle updates.
                    readonly property var previewMidpoints: chart.previewing ? midpoints() : null
                    function midpoints() {
                        const limits = []
                        let left = 0
                        for (let i = 1; i < chart.samples.length; ++i) {
                            const right = chart.fraction(i)
                            limits.push((left + right) / 2)
                            left = right
                        }
                        return limits
                    }
                    function nearest() {
                        const pos = (mouseX + x) / plot.width
                        // A press can start a preview without a preceding hover.
                        const limits = previewMidpoints ?? midpoints()
                        for (let i = 0; i < limits.length; ++i)
                            if (pos < limits[i]) return i
                        return limits.length
                    }
                    onPositionChanged: if (pressed ? start >= 0 : containsMouse) chart.previewing = true
                    onExited: if (!pressed) chart.previewing = false
                    onCanceled: { start = -1; chart.previewing = false }
                    onPressed: {
                        chart.forceActiveFocus(Qt.MouseFocusReason)
                        start = nearest()
                        chart.previewing = true
                    }
                    onReleased: {
                        if (start < 0) return
                        const end = nearest()
                        chart.select(end, end === start && end === chart.pinned)
                        start = -1
                    }
                }
            }
        }
    }
}
