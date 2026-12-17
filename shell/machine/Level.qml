import QtQuick
import qs.controls
import qs.theme

Card {
    id: root

    required property string title
    required property real value

    signal moved(real value)

    Item {
        width: parent.width
        height: 16

        Label {
            strong: true
            text: root.title
        }

        Label {
            anchors.right: parent.right
            text: `${Math.round(root.value * 100)}%`
            font.features: ({tnum: 1})
        }
    }

    Slider {
        width: parent.width
        label: root.title
        value: root.value
        onMoved: value => root.moved(value)
    }
}
