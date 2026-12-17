import QtQuick
import qs.theme

// A button of the menu bar, as wide as what it holds.
Rectangle {
    id: root

    required property string label
    // What does the same from the keyboard, for the tip.
    property string keys
    property bool on: false
    property int padding: 8
    readonly property alias hovered: mouse.containsMouse
    default property alias content: row.data

    signal clicked
    signal rightClicked
    signal middleClicked
    // How far the wheel turned: 120 is one notch, and up is positive.
    signal scrolled(int delta)

    implicitWidth: row.implicitWidth + 2 * padding
    implicitHeight: 24
    radius: 6
    color: on || mouse.pressed ? Theme.track : mouse.containsMouse ? Theme.card : "transparent"

    Accessible.role: Accessible.Button
    Accessible.name: label
    Accessible.onPressAction: root.clicked()

    Row {
        id: row

        anchors.centerIn: parent
        spacing: 10
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        onClicked: event => event.button === Qt.RightButton ? root.rightClicked() : event.button === Qt.MiddleButton ? root.middleClicked() : root.clicked()
        onWheel: event => root.scrolled(event.angleDelta.y)
    }
}
