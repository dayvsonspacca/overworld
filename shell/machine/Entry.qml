import QtQuick
import qs.controls
import qs.theme

// A line of a list of networks or devices.
Rectangle {
    id: root

    required property string title
    property string detail
    required property string path

    signal clicked

    width: parent?.width ?? 0
    height: 38
    radius: Theme.radius + 2
    color: mouse.containsMouse ? Theme.card : "transparent"
    border.width: activeFocus ? 2 : 0
    border.color: Theme.accent
    activeFocusOnTab: true

    Accessible.role: Accessible.Button
    Accessible.name: detail ? `${title}, ${detail}` : title
    Keys.onSpacePressed: clicked()
    Keys.onReturnPressed: clicked()

    Glyph {
        anchors.verticalCenter: parent.verticalCenter
        x: 8
        path: root.path
    }

    Label {
        anchors.verticalCenter: parent.verticalCenter
        x: 34
        width: parent.width - x - state.implicitWidth - 16
        text: root.title
    }

    Label {
        id: state

        anchors.verticalCenter: parent.verticalCenter
        anchors.right: parent.right
        anchors.rightMargin: 8
        text: root.detail
        color: Theme.muted
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
}
