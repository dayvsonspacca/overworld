import QtQuick
import qs.controls
import qs.theme

Rectangle {
    id: root

    property alias text: label.text
    property bool current: false

    signal picked
    signal pointed(bool inside)

    width: parent.width
    height: 32
    radius: Theme.radius
    color: current ? Theme.accent : "transparent"

    Accessible.role: Accessible.MenuItem
    Accessible.name: text
    Accessible.onPressAction: root.picked()

    Label {
        id: label

        anchors.verticalCenter: parent.verticalCenter
        x: 10
        color: root.current ? Theme.accentText : Theme.text
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        onClicked: root.picked()
        onContainsMouseChanged: root.pointed(containsMouse)
    }
}
