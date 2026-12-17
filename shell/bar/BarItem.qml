import QtQuick
import qs.theme

// A button of the menu bar, as wide as what it holds.
Rectangle {
    id: root

    required property string label
    property bool on: false
    default property alias content: row.data

    signal clicked
    signal scrolled(bool up)

    implicitWidth: row.implicitWidth + 16
    implicitHeight: 24
    radius: 6
    color: on ? Theme.track : mouse.containsMouse ? Theme.card : "transparent"

    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.onPressAction: root.clicked()

    Row {
        id: row

        anchors.centerIn: parent
        spacing: 10
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        onClicked: root.clicked()
        onWheel: event => root.scrolled(event.angleDelta.y > 0)
    }
}
