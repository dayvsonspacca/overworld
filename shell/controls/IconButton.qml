import QtQuick
import qs.theme

Rectangle {
    id: root

    required property string label
    property alias path: icon.path
    property alias grid: icon.grid
    property alias size: icon.size
    property bool filled: false

    signal clicked

    implicitWidth: 32
    implicitHeight: 32
    radius: Theme.radius
    color: filled ? Theme.accent : mouse.containsMouse ? Theme.selected : "transparent"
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
    }
}
