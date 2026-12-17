import QtQuick
import qs.theme

Rectangle {
    id: root

    required property string label
    property alias path: icon.path
    property alias grid: icon.grid
    property alias size: icon.size
    property alias solid: icon.solid
    property alias tint: icon.color
    property bool filled: false
    // Its color while nothing happens to it.
    property color rest: "transparent"
    readonly property bool hovered: enabled && mouse.containsMouse
    // Drawn as under the cursor. A place beside it that does the same can light it too.
    property bool lit: hovered

    signal clicked

    implicitWidth: 32
    implicitHeight: 32
    radius: Theme.radius
    color: filled ? (lit ? Theme.accentLit : Theme.accent) : lit ? Theme.hover : rest
    border.width: activeFocus ? 2 : 0
    border.color: filled ? Theme.text : Theme.accent
    activeFocusOnTab: true

    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.onPressAction: root.clicked()
    Keys.onSpacePressed: clicked()
    Keys.onReturnPressed: clicked()

    Icon {
        id: icon

        anchors.centerIn: parent
        color: root.filled ? Theme.accentText : Theme.text
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
        // It sinks with no animation, so that even a short press is felt, and comes back with one.
        onContainsPressChanged: {
            rise.running = !containsPress;
            if (containsPress)
                root.scale = 0.86;
        }
    }

    NumberAnimation {
        id: rise

        target: root
        property: "scale"
        to: 1
        duration: 180
        easing.type: Easing.OutCubic
    }
}
