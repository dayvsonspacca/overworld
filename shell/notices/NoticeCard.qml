import Quickshell.Services.Notifications
import QtQuick
import qs.controls
import qs.theme

Rectangle {
    id: root

    required property Notification notice
    readonly property var actions: (notice?.actions ?? []).filter(a => a.identifier !== "default")
    property alias hovered: hover.hovered
    readonly property bool critical: Notices.critical(notice)
    // Whether a click on it opens something.
    readonly property bool opens: Notices.action(notice) !== null || Notices.window(notice) !== null

    signal clicked
    signal dismissed

    implicitHeight: content.implicitHeight + 24
    radius: 18
    color: Theme.glass
    border.width: critical ? 1 : 0
    border.color: critical ? Theme.danger : Theme.edge

    HoverHandler {
        id: hover
    }

    MouseArea {
        anchors.fill: parent
        cursorShape: root.opens ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.clicked()
    }

    AppIcon {
        x: 12
        y: 12
        side: 32
        source: root.notice ? Notices.icon(root.notice) : ""
    }

    Column {
        id: content

        x: 54
        y: 12
        width: parent.width - x - 12
        spacing: 2

        Item {
            width: parent.width
            height: title.implicitHeight

            Label {
                id: title

                width: parent.width - 60
                strong: true
                text: root.notice?.summary ?? ""
                color: root.critical ? Theme.danger : Theme.text
            }

            Label {
                anchors.right: parent.right
                visible: !close.shown
                text: root.notice ? Qt.formatTime(Notices.arrivals[root.notice.id], "h:mm AP") : ""
                color: Theme.muted
                font.pixelSize: 12
            }
        }

        Label {
            width: parent.width
            visible: text !== ""
            // Some apps send markup though it isn't offered.
            text: (root.notice?.body ?? "").replace(/<[^>]*>/g, "")
            wrapMode: Text.Wrap
            maximumLineCount: 4
            color: Theme.muted
        }

        Flow {
            visible: root.actions.length > 0
            width: parent.width
            topPadding: 8
            spacing: 6

            Repeater {
                model: root.actions

                TextButton {
                    required property NotificationAction modelData

                    implicitHeight: 28
                    text: modelData.text
                    onClicked: modelData.invoke()
                }
            }
        }
    }

    IconButton {
        id: close

        readonly property bool shown: hover.hovered || activeFocus

        // Not `visible`, which would keep the focus from ever reaching it.
        opacity: shown ? 1 : 0
        anchors.right: parent.right
        anchors.rightMargin: 8
        y: 8
        implicitWidth: 26
        implicitHeight: 26
        grid: 16
        size: 12
        label: "Dismiss"
        path: Glyphs.close
        onClicked: {
            if (activeFocus)
                nextItemInFocusChain().forceActiveFocus(Qt.TabFocusReason);
            root.dismissed();
        }
    }
}
