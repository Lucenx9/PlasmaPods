import QtQuick

Item {
    id: art
    implicitWidth: 132
    implicitHeight: 115
    property real opening: 0

    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        y: 98
        width: 82
        height: 7
        radius: 4
        color: "#22000000"
    }
    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        y: 34 - art.opening * 18
        width: 112
        height: 48
        radius: 23
        border.color: "#afb4bd"
        gradient: Gradient {
            GradientStop { position: 0; color: "#fafbff" }
            GradientStop { position: 1; color: "#b1b8c2" }
        }
        Rectangle {
            anchors.fill: parent
            anchors.margins: 5
            opacity: art.opening
            radius: 19
            color: "#b6bdc9"
            border.color: "#f8faff"
        }
    }
    Item {
        width: art.width
        height: 75
        clip: true
        Repeater {
            model: 2
            Image {
                required property int index
                width: 43
                height: 57
                sourceSize: Qt.size(86, 114)
                source: Qt.resolvedUrl("../images/bud.svg")
                mirror: index === 1
                readonly property int side: index === 0 ? -1 : 1
                rotation: side * 11 * art.opening
                x: (art.width - width) / 2 + side * (21 + 4 * art.opening)
                y: 54 - 46 * art.opening
            }
        }
    }
    Item {
        anchors.horizontalCenter: parent.horizontalCenter
        y: 54
        width: 116
        height: 48
        clip: true
        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: parent.height + radius
            radius: 25
            border.color: "#afb4bd"
            gradient: Gradient {
                GradientStop { position: 0.35; color: "#ffffff" }
                GradientStop { position: 0.8; color: "#eff2f5" }
                GradientStop { position: 1; color: "#bbc0ca" }
            }
        }
        Rectangle { width: parent.width; height: 1; color: "#a1a7b3" }
        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 38
            height: 3
            radius: 2
            color: "#d9dce1"
        }
        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            y: 12
            width: 4
            height: 4
            radius: 2
            color: "#26bf76"
            opacity: art.opening
        }
    }
}
