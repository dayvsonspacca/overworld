import QtQuick
import qs.theme

Rectangle {
    radius: Theme.radiusPanel
    color: Theme.glass
    border.width: 1
    border.color: Theme.edge

    // Keeps a click on the glass from reaching what closes it.
    MouseArea {
        anchors.fill: parent
    }
}
