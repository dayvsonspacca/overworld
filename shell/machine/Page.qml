import QtQuick
import qs.controls
import qs.theme

// The details of a toggle, in place of the controls.
Card {
    id: root

    required property string title
    required property string path
    property bool on: false

    signal back
    signal switched

    Item {
        width: parent.width
        height: 34

        IconButton {
            anchors.verticalCenter: parent.verticalCenter
            implicitWidth: 28
            implicitHeight: 28
            grid: 16
            size: 14
            label: "Back"
            path: Glyphs.left
            onClicked: root.back()
        }

        Label {
            anchors.verticalCenter: parent.verticalCenter
            x: 36
            strong: true
            text: root.title
        }

        IconButton {
            anchors.right: parent.right
            implicitWidth: 34
            implicitHeight: 34
            radius: 17
            grid: 16
            size: 16
            filled: root.on
            rest: Theme.card
            path: root.path
            label: `${root.title}: ${root.on ? "On" : "Off"}`
            onClicked: root.switched()
        }
    }
}
