import QtQuick
import qs.controls
import qs.theme

Rectangle {
    id: root

    property alias text: label.text

    signal clicked

    width: parent.width
    height: 32
    radius: Theme.radius
    color: mouse.containsMouse ? Theme.accent : "transparent"

    Accessible.role: Accessible.MenuItem
    Accessible.name: text

    Label {
        id: label

        anchors.verticalCenter: parent.verticalCenter
        x: 10
        color: mouse.containsMouse ? Theme.accentText : Theme.text
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        onClicked: root.clicked()
    }
}
