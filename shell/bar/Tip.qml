import Quickshell
import QtQuick
import qs.controls
import qs.desk
import qs.theme

// The name of what the cursor rests on, under the bar.
PopupWindow {
    id: root

    property BarItem item: null
    property bool rested: false

    function follow(item: BarItem): void {
        if (item.hovered) {
            root.item = item;
            if (!Desk.panel)
                rest.restart();
        } else if (root.item === item && !Desk.posing) {
            // What is on the screen stays there for its picture.
            root.item = null;
            rested = false;
            rest.stop();
        }
    }

    anchor.rect.x: item ? Math.max(8, Math.min(anchor.window.width - width - 8, item.mapToItem(null, item.width / 2, 0).x - width / 2)) : 0
    anchor.rect.y: Theme.barHeight + 4
    implicitWidth: row.width + 20
    implicitHeight: 26
    visible: rested && item !== null
    color: "transparent"
    mask: Region {}

    Timer {
        id: rest

        interval: 500
        onTriggered: root.rested = true
    }

    Connections {
        target: Desk

        function onPanelChanged(): void {
            root.rested = false;
            rest.stop();
        }

        function onPosingChanged(): void {
            if (!Desk.posing && root.item)
                root.follow(root.item);
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: Theme.radius
        color: Theme.background
        border.width: 1
        border.color: Theme.line

        Row {
            id: row

            anchors.centerIn: parent
            spacing: 10

            Label {
                width: Math.min(implicitWidth, 320)
                text: root.item?.label ?? ""
            }

            Label {
                visible: text !== ""
                text: root.item?.keys ?? ""
                color: Theme.muted
            }
        }
    }
}
