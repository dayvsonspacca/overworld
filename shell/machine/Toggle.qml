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
        id: button

        implicitWidth: 34
        implicitHeight: 34
        anchors.verticalCenter: parent.verticalCenter
        radius: 17
        grid: 16
        size: 16
        filled: root.on
        color: root.on ? Theme.accent : Theme.card
        path: root.path
        label: `${root.title}: ${root.detail}`
        onClicked: root.clicked()
    }

    Column {
        anchors.verticalCenter: parent.verticalCenter
        x: 44
        width: parent.width - x

        Label {
            width: parent.width
            strong: true
            text: root.title
        }

        Label {
            width: parent.width
            text: root.detail
            color: Theme.muted
            font.pixelSize: 12
        }
    }

    MouseArea {
        anchors.fill: parent
        anchors.leftMargin: 40
        cursorShape: root.opens ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.opens ? root.opened() : root.clicked()
    }
}
