import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.impl as Impl

// Kirigami 6.24 skips its mask shader on Qt Quick's software renderer.
Impl.IconImage {
    required property string symbol
    required property int size
    readonly property bool localFile: symbol.includes("/")
    name: localFile ? "" : symbol
    source: localFile ? symbol : ""
    sourceSize: Qt.size(size, size)
    Layout.preferredWidth: size
    Layout.preferredHeight: size
}
