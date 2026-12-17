import Quickshell.Widgets
import QtQuick
import qs.controls
import qs.theme

// An app of the Dock. It grows under the cursor, and its neighbours a little.
Item {
    id: root

    required property string label
    property string icon
    property bool running: false
    property bool near: false
    readonly property bool hovered: mouse.containsMouse
    default property alias content: holder.data

    signal picked
    // A new window, by a middle click.
    signal another
    signal asked

    readonly property real growth: hovered ? 1.35 : near ? 1.15 : 1

    width: 44 * growth
    height: 44

    Behavior on width {
        NumberAnimation { duration: 140; easing.type: Easing.OutCubic }
    }

    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.onPressAction: root.picked()

    Item {
        id: holder

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        width: 44
        height: 44
        scale: root.width / 44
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
        anchors.horizontalCenter: parent.horizontalCenter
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
        width: name.implicitWidth + 20
        height: 26
        radius: Theme.radius
        color: Theme.background
        border.width: 1
        border.color: Theme.line

        Label {
            id: name

            anchors.centerIn: parent
            text: root.label
        }
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        anchors.topMargin: -12
        anchors.bottomMargin: -12
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        onClicked: event => event.button === Qt.RightButton ? root.asked() : event.button === Qt.MiddleButton ? root.another() : root.picked()
    }
}
