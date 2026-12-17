import QtQuick
import qs.theme

Rectangle {
    id: root

    required property string text
    property bool filled: false
    property bool checked: false
    // For what can't be undone.
    property bool danger: false
    readonly property bool hovered: enabled && mouse.containsMouse

    signal clicked

    implicitWidth: label.implicitWidth + 28
    implicitHeight: 32
    radius: height / 2
    color: danger ? Theme.danger : filled || checked ? (hovered ? Theme.accentLit : Theme.accent) : hovered ? Theme.hover : Theme.track
    border.width: activeFocus ? 2 : 0
    border.color: Theme.text
    activeFocusOnTab: true

    Accessible.role: Accessible.Button
    Accessible.name: text
    Accessible.onPressAction: root.clicked()
    Keys.onSpacePressed: clicked()
    Keys.onReturnPressed: clicked()

    Text {
        id: label

        anchors.centerIn: parent
        width: Math.min(implicitWidth, root.width - 20)
        text: root.text
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: root.filled || root.checked || root.danger ? Theme.accentText : Theme.text
        font.family: Theme.sans
        font.pixelSize: Theme.small
        font.variableAxes: Theme.strong
    }

    MouseArea {
        id: mouse

        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
        // As IconButton does, though less, as it is wider.
        onContainsPressChanged: {
            rise.running = !containsPress;
            if (containsPress)
                root.scale = 0.96;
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
