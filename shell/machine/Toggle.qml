import QtQuick
import qs.controls
import qs.theme

// A round switch with what it controls beside it. `opened` goes to its details, where it has some.
Item {
    id: root

    required property string title
    required property string detail
    required property string path
    property bool on: false
    property bool opens: false

    signal clicked
    signal opened

    implicitHeight: 36

    IconButton {
        implicitWidth: 34
        implicitHeight: 34
        anchors.verticalCenter: parent.verticalCenter
        radius: 17
        grid: 16
        size: 16
        filled: root.on
        rest: Theme.card
        lit: hovered || (words.containsMouse && !root.opens)
        path: root.path
        label: `${root.title}: ${root.detail}`
        onClicked: root.clicked()
    }

    Rectangle {
        id: door

        readonly property bool lit: root.opens && words.containsMouse

        x: 38
        width: parent.width - x
        height: parent.height
        radius: Theme.radius + 2
        color: lit ? Theme.hover : "transparent"
        border.width: activeFocus ? 2 : 0
        border.color: Theme.accent
        activeFocusOnTab: root.opens

        Accessible.role: root.opens ? Accessible.Button : Accessible.StaticText
        Accessible.name: root.opens ? `Open ${root.title}` : root.title
        Keys.onSpacePressed: root.opened()
        Keys.onReturnPressed: root.opened()

        Column {
            anchors.verticalCenter: parent.verticalCenter
            x: 6
            width: parent.width - x - (root.opens ? 20 : 0)

            Label {
                width: parent.width
                strong: true
                text: root.title
            }

            Label {
                width: parent.width
                text: root.detail
                color: door.lit ? Theme.text : Theme.muted
                font.pixelSize: 12
            }
        }

        Glyph {
            visible: root.opens
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: 6
            size: 10
            path: Glyphs.right
            color: door.lit ? Theme.text : Theme.muted
        }

        MouseArea {
            id: words

            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.opens ? root.opened() : root.clicked()
        }
    }
}
