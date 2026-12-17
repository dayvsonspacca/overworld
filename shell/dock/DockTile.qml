import QtQuick
import qs.controls
import qs.theme

// An app of the Dock, which says where it goes, how much it grows and whether the cursor is on it.
// A picture can take the place of its icon, and beside it there can be more, in the room its slot has for it.
Item {
    id: root

    required property string label
    required property string icon
    property string cover: ""
    property bool running: false
    // It was called and has no window yet.
    property bool starting: false
    required property var slot
    property bool hovered: false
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

        // Fades at once, so that even a short press is seen, and comes back slower.
        NumberAnimation on opacity {
            id: back

            running: false
            to: 1
            duration: 180
            easing.type: Easing.OutCubic
        }

        AppIcon {
            visible: !cover.ready
            source: root.icon
        }

        // Drawn larger than it shows, so that it stays sharp as it grows.
        Cover {
            id: cover

            width: 64
            height: 64
            scale: 44 / width
            transformOrigin: Item.TopLeft
            layer.enabled: true
            layer.smooth: true
            radius: 15
            url: root.cover
        }

        Rectangle {
            visible: cover.ready
            x: 28
            y: 28
            width: 20
            height: 20
            radius: 6
            color: Theme.background

            AppIcon {
                anchors.centerIn: parent
                side: 16
                source: root.icon
            }
        }
    }

    Rectangle {
        id: dot

        visible: root.running || root.starting
        anchors.horizontalCenter: holder.horizontalCenter
        anchors.top: parent.bottom
        anchors.topMargin: 4
        width: 4
        height: 4
        radius: 2
        color: Theme.text

        SequentialAnimation on opacity {
            running: root.starting
            loops: Animation.Infinite
            onStopped: dot.opacity = 1

            NumberAnimation { to: 0.35; duration: 700; easing.type: Easing.InOutSine }
            NumberAnimation { to: 1; duration: 700; easing.type: Easing.InOutSine }
        }
    }

    Rectangle {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.top
        anchors.bottomMargin: 30
        visible: root.hovered
        width: name.width + 20
        height: name.height + 10
        radius: Theme.radius
        color: Theme.background
        border.width: 1
        border.color: Theme.line

        Label {
            id: name

            anchors.centerIn: parent
            width: Math.min(implicitWidth, 420)
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            maximumLineCount: 2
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
        onContainsPressChanged: {
            back.running = !containsPress;
            if (containsPress)
                holder.opacity = 0.65;
        }
    }

    Item {
        id: beside

        visible: root.slot.beside > 0
        x: 44 * root.slot.growth
        width: root.slot.beside
        height: parent.height
    }
}
