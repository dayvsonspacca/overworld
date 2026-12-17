import QtQuick
import qs.controls
import qs.theme

// The details of a toggle, in place of the controls.
Card {
    id: root

    required property string title

    signal back

    Item {
        width: parent.width
        height: 28

        IconButton {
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
    }
}
