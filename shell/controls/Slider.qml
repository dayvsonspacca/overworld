import QtQuick
import qs.theme

// A level from 0 to 1. `moved` asks for a new one; `value` follows what it controls.
Item {
    id: root

    required property string label
    property real value: 0

    signal moved(real value)

    function step(by: real): void {
        moved(Math.max(0, Math.min(1, value + by)));
    }

    implicitHeight: 26
    activeFocusOnTab: true

    Accessible.role: Accessible.Slider
    Accessible.name: label
    Accessible.onIncreaseAction: step(0.05)
    Accessible.onDecreaseAction: step(-0.05)
    Keys.onLeftPressed: step(-0.05)
    Keys.onRightPressed: step(0.05)

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: Theme.track
    }

    Rectangle {
        width: Math.max(height, knob.x + knob.width)
        height: parent.height
        radius: height / 2
        color: Theme.accent
    }

    Rectangle {
        id: knob

        x: Math.max(0, Math.min(1, root.value)) * (parent.width - width)
        width: parent.height
        height: parent.height
        radius: height / 2
        color: "#ffffff"
        border.width: 1
        border.color: Theme.accent
    }

    // Over the bar, which would hide it.
    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: "transparent"
        border.width: root.activeFocus ? 2 : 0
        border.color: Theme.text
    }

    MouseArea {
        function pick(x: real): void {
            root.moved(Math.max(0, Math.min(1, (x - knob.width / 2) / (width - knob.width))));
        }

        anchors.fill: parent
        onPressed: event => pick(event.x)
        onPositionChanged: event => pick(event.x)
        onWheel: event => root.step(event.angleDelta.y > 0 ? 0.05 : -0.05)
    }
}
