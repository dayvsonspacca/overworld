import QtQuick
import qs.theme

Rectangle {
    id: root

    required property string text
    property bool filled: false
    property bool checked: false

    signal clicked

    implicitWidth: label.implicitWidth + 28
    implicitHeight: 32
    radius: 16
    color: filled || checked ? Theme.accent : mouse.containsMouse ? Theme.selected : "transparent"
    border.width: activeFocus ? 2 : 1
    border.color: activeFocus ? Theme.text : filled || checked ? Theme.accent : Theme.line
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
        color: root.filled || root.checked ? Theme.accentText : Theme.text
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
    }
}
