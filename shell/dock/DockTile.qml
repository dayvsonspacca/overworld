import Quickshell.Widgets
import QtQuick
import qs.controls
import qs.theme

// An app of the Dock, which says where it goes, how much it grows and whether the cursor is on it.
// Beside its icon it can hold more, in the room its slot has for it.
Item {
    id: root

    required property string label
    property string icon
    property bool running: false
    required property var slot
    property bool hovered: false
    default property alias content: holder.data
    property alias beside: beside.data

    signal picked
    // A new window, by a middle click.
    signal another
    signal asked

    x: slot.x
    width: slot.width
    height: 44

    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.onPressAction: root.picked()

    Rectangle {
        visible: root.slot.beside > 0
        anchors.fill: parent
        radius: 12
        color: Theme.card
    }

    Item {
        id: holder

        x: 22 * (root.slot.growth - 1)
        anchors.bottom: parent.bottom
        width: 44
        height: 44
        scale: root.slot.growth
        transformOrigin: Item.Bottom

        IconImage {
            visible: root.icon !== ""
            anchors.fill: parent
            source: root.icon
            mipmap: true
        }
    }

    Rectangle {
        visible: root.running
        anchors.horizontalCenter: holder.horizontalCenter
        anchors.top: parent.bottom
        anchors.topMargin: 4
        width: 4
        height: 4
        radius: 2
        color: Theme.text
    }

    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.top
        anchors.bottomMargin: 30
        visible: root.hovered
        width: name.width + 20
        height: 26
        radius: Theme.radius
        color: Theme.background
        border.width: 1
        border.color: Theme.line

        Label {
            id: name

            anchors.centerIn: parent
            width: Math.min(implicitWidth, 320)
            text: root.label
        }
    }

    // It takes in the gap to the next tile, half on each side.
    MouseArea {
        anchors.fill: parent
        anchors.margins: -12
        anchors.leftMargin: -3
        anchors.rightMargin: -3
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        onClicked: event => event.button === Qt.RightButton ? root.asked() : event.button === Qt.MiddleButton ? root.another() : root.picked()
    }

    Item {
        id: beside

        visible: root.slot.beside > 0
        x: 44 * root.slot.growth
        width: root.slot.beside
        height: parent.height
    }
}
