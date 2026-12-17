import QtQuick
import qs.acp
import qs.controls
import qs.theme

Rectangle {
    id: root

    signal picked

    color: Theme.raised

    Item {
        id: head

        width: parent.width
        height: 52

        Text {
            anchors.verticalCenter: parent.verticalCenter
            x: 18
            text: "Chat"
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: Theme.body
            font.variableAxes: Theme.strong
        }

        IconButton {
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            anchors.rightMargin: 10
            label: "New conversation"
            path: "M12 5v14M5 12h14"
            onClicked: {
                Chats.compose();
                root.picked();
            }
        }
    }

    ListView {
        id: view

        anchors.top: head.bottom
        anchors.bottom: parent.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: 8
        anchors.topMargin: 0
        spacing: 2
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: Chats.list

        delegate: Rectangle {
            id: row

            required property var modelData
            readonly property bool on: Chats.current?.session === modelData.id

            function open(): void {
                Chats.open(modelData.id);
                root.picked();
            }

            width: view.width
            height: 34
            radius: Theme.radius
            color: on ? Theme.selected : hover.hovered ? Qt.alpha(Theme.selected, 0.5) : "transparent"
            border.width: activeFocus ? 2 : 0
            border.color: Theme.accent
            activeFocusOnTab: true

            Accessible.role: Accessible.Button
            Accessible.name: modelData.title
            Keys.onSpacePressed: open()
            Keys.onReturnPressed: open()

            HoverHandler {
                id: hover
            }

            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: row.open()
            }

            Text {
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: parent.left
                anchors.right: archive.visible ? archive.left : parent.right
                anchors.leftMargin: 10
                anchors.rightMargin: 8
                text: row.modelData.title
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: Theme.small + 1
            }

            IconButton {
                id: archive

                visible: (hover.hovered || activeFocus || row.activeFocus) && Acp.capabilities?.session?.archive !== undefined
                anchors.verticalCenter: parent.verticalCenter
                anchors.right: parent.right
                anchors.rightMargin: 2
                implicitWidth: 30
                implicitHeight: 30
                label: `Archive ${row.modelData.title}`
                path: "M4 5h16v4H4zM6 9v10h12V9M10 13h4"
                onClicked: Chats.archive(row.modelData.id)
            }
        }
    }
}
