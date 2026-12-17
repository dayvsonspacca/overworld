import QtQuick
import qs.controls
import qs.theme

// A line of a list of networks or devices.
Rectangle {
    id: root

    required property string title
    property string detail
    // What a click does, shown in place of the detail when the cursor or the focus is here.
    property string action
    readonly property bool offers: action !== "" && (mouse.containsMouse || activeFocus)
    required property string path

    signal clicked

    width: parent?.width ?? 0
    height: 38
    radius: Theme.radius + 2
    color: mouse.containsMouse ? Theme.hover : "transparent"
    border.width: activeFocus ? 2 : 0
    border.color: Theme.accent
    activeFocusOnTab: true

    Accessible.role: Accessible.Button
    Accessible.name: [title, detail, action].filter(text => text).join(", ")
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
        text: root.offers ? root.action : root.detail
        color: root.offers || mouse.containsMouse ? Theme.text : Theme.muted
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
}
