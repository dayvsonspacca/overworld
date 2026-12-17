import QtQuick
import qs.controls
import qs.theme

Card {
    id: root

    required property string title
    required property real value
    // For a level that can also be silenced: the icon of the button that does it.
    property string path
    property bool muted: false

    signal moved(real value)
    signal toggled

    Item {
        width: parent.width
        height: 16

        Label {
            id: name

            strong: true
            text: root.title
        }

        IconButton {
            visible: root.path !== ""
            anchors.verticalCenter: parent.verticalCenter
            anchors.left: name.right
            anchors.leftMargin: 4
            implicitWidth: 26
            implicitHeight: 26
            radius: 13
            grid: 16
            size: 14
            path: root.path
            label: root.muted ? `Unmute ${root.title}` : `Mute ${root.title}`
            onClicked: root.toggled()
        }

        Label {
            anchors.right: parent.right
            text: root.muted ? "Muted" : `${Math.round(root.value * 100)}%`
            font.features: ({tnum: 1})
        }
    }

    Slider {
        width: parent.width
        opacity: root.muted ? 0.4 : 1
        // As one picture, or the bar shows through the knob.
        layer.enabled: root.muted
        label: root.title
        value: root.value
        onMoved: value => root.moved(value)
    }
}
