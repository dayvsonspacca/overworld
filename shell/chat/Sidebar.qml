import Quickshell
import QtQuick
import qs.acp
import qs.controls
import qs.desk
import qs.theme

Rectangle {
    id: root

    // In a narrow window it lies over the conversation, until it is closed.
    property bool covers: false

    signal closed

    color: Theme.raised

    Item {
        id: head

        width: parent.width
        height: 52

        IconButton {
            visible: root.covers
            anchors.verticalCenter: parent.verticalCenter
            x: 10
            grid: 16
            label: "Back to the conversation"
            path: Glyphs.left
            onClicked: root.closed()
        }

        Text {
            anchors.verticalCenter: parent.verticalCenter
            x: root.covers ? 52 : 18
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
                root.closed();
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
        // By name alone, so that a row outlives the changes in the list.
        model: ScriptModel {
            values: Chats.list.map(c => c.id)
        }

        delegate: Rectangle {
            id: row

            required property string modelData
            required property int index
            readonly property string title: Chats.name(modelData)
            readonly property Chat chat: Chats.opened[modelData] ?? null
            readonly property bool on: chat !== null && Chats.current === chat
            // Beside the conversation in view, which shows all this by itself.
            readonly property bool seen: on && !root.covers
            readonly property bool asks: !seen && (chat?.questions.length ?? 0) > 0
            readonly property bool works: !seen && !asks && (chat?.working ?? false)
            readonly property bool cut: !seen && name.truncated
            readonly property bool rested: hover.hovered || activeFocus
            // Asked to archive, which it does when asked again.
            property bool leaving: false

            function open(): void {
                Chats.open(modelData);
                root.closed();
            }

            function archive(): void {
                // The keyboard goes on to the row that takes its place.
                if (sure.activeFocus)
                    (view.itemAtIndex(index + 1) ?? view.itemAtIndex(index - 1))?.forceActiveFocus(Qt.TabFocusReason);
                leaving = false;
                Chats.archive(modelData);
            }

            width: view.width
            height: 34
            radius: Theme.radius
            color: on ? Theme.selected : hover.hovered ? Qt.alpha(Theme.selected, 0.5) : "transparent"
            border.width: activeFocus ? 2 : 0
            border.color: Theme.accent
            activeFocusOnTab: true

            Accessible.role: Accessible.Button
            Accessible.name: asks ? `${title}. Waits for an answer` : works ? `${title}. Working` : title
            Keys.onSpacePressed: open()
            Keys.onReturnPressed: open()
            onActiveFocusChanged: if (activeFocus) view.positionViewAtIndex(index, ListView.Contain)
            onRestedChanged: tip.follow(row)

            HoverHandler {
                id: hover
            }

            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: row.open()
            }

            Text {
                id: name

                anchors.verticalCenter: parent.verticalCenter
                anchors.left: parent.left
                anchors.right: dot.visible ? dot.left : end.left
                anchors.leftMargin: 10
                anchors.rightMargin: 8
                text: row.title
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: Theme.small + 1
                font.variableAxes: row.asks ? Theme.strong : {}
            }

            // Still when it waits for an answer, and fading in and out while it works.
            Rectangle {
                id: dot

                visible: row.asks || row.works
                anchors.verticalCenter: parent.verticalCenter
                anchors.right: end.left
                anchors.rightMargin: end.width ? 4 : 12
                width: 7
                height: 7
                radius: 3.5
                color: Theme.accent

                SequentialAnimation on opacity {
                    running: row.works
                    loops: Animation.Infinite
                    onStopped: dot.opacity = 1
                    NumberAnimation { to: 0.35; duration: 700; easing.type: Easing.InOutSine }
                    NumberAnimation { to: 1; duration: 700; easing.type: Easing.InOutSine }
                }
            }

            Row {
                id: end

                anchors.verticalCenter: parent.verticalCenter
                anchors.right: parent.right
                anchors.rightMargin: width ? 2 : 0

                IconButton {
                    id: archive

                    visible: !row.leaving && (hover.hovered || activeFocus || row.activeFocus) && Acp.capabilities?.session?.archive !== undefined
                    implicitWidth: 30
                    implicitHeight: 30
                    label: `Archive ${row.title}`
                    path: "M4 5h16v4H4zM6 9v10h12V9M10 13h4"
                    onClicked: {
                        const keys = activeFocus;
                        row.leaving = true;
                        if (keys)
                            sure.forceActiveFocus(Qt.TabFocusReason);
                    }
                }

                TextButton {
                    id: sure

                    visible: row.leaving
                    implicitHeight: 26
                    text: "Archive"
                    Accessible.name: `Archive ${row.title}, for sure`
                    Keys.onEscapePressed: row.forceActiveFocus(Qt.TabFocusReason)
                    onActiveFocusChanged: if (!activeFocus) row.leaving = false
                    onClicked: row.archive()
                }
            }

            Timer {
                interval: 3000
                running: row.leaving && !sure.activeFocus
                onTriggered: row.leaving = false
            }
        }
    }

    // The whole title of a row that had to cut it.
    Rectangle {
        id: tip

        property Item row: null
        property bool due: false

        function follow(item: Item): void {
            // What is on the screen stays there for its picture.
            if (Desk.posing || !item || (row !== item && !item.rested))
                return;
            due = false;
            row = item.rested ? item : null;
            rest.restart();
        }

        visible: due && (row?.cut ?? false)
        x: 8
        y: row ? view.y + row.y - view.contentY + row.height + 2 : 0
        width: whole.width + 20
        height: whole.height + 10
        radius: Theme.radius
        color: Theme.background
        border.width: 1
        border.color: Theme.line

        Text {
            id: whole

            x: 10
            y: 5
            width: Math.min(implicitWidth, 420, (root.covers ? root.width : 480) - 36)
            text: tip.row?.title ?? ""
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: 4
            elide: Text.ElideRight
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: Theme.small
        }

        Timer {
            id: rest

            interval: 500
            onTriggered: tip.due = true
        }

        Connections {
            target: Desk

            function onPosingChanged(): void {
                if (!tip.row?.rested)
                    tip.follow(tip.row);
            }
        }
    }
}
