import QtQuick
import qs.controls
import qs.theme

// One item of a conversation: what the person said, what the agent said, or something it did.
Item {
    id: root

    required property string kind
    required property string body
    required property string title
    required property string status
    property real sidePadding: 0

    implicitHeight: content.implicitHeight

    Loader {
        id: content

        x: root.sidePadding
        width: root.width - root.sidePadding * 2
        sourceComponent: root.kind === "user" ? user : root.kind === "tool" ? tool : agent
    }

    Component {
        id: user

        Item {
            implicitHeight: bubble.height

            Rectangle {
                id: bubble

                anchors.right: parent.right
                width: Math.min(said.implicitWidth + 28, parent.width * 0.8)
                height: said.implicitHeight + 20
                radius: Theme.radiusLarge
                color: Theme.selected

                TextEdit {
                    id: said

                    x: 14
                    y: 10
                    width: parent.width - 28
                    text: root.body
                    textFormat: TextEdit.PlainText
                    wrapMode: TextEdit.Wrap
                    readOnly: true
                    selectByMouse: true
                    color: Theme.text
                    selectionColor: Theme.accent
                    selectedTextColor: Theme.accentText
                    font.family: Theme.sans
                    font.pixelSize: Theme.body
                }
            }
        }
    }

    Component {
        id: agent

        Prose {
            source: root.body
        }
    }

    Component {
        id: tool

        Column {
            id: call

            property bool open: false

            spacing: 8

            Item {
                width: parent.width
                height: 28
                activeFocusOnTab: root.body !== ""

                Accessible.role: Accessible.Button
                Accessible.name: `${name.text}. ${call.open ? "Hide" : "Show"} the result`
                Keys.onSpacePressed: call.open = !call.open
                Keys.onReturnPressed: call.open = !call.open

                Rectangle {
                    anchors.fill: parent
                    anchors.leftMargin: -6
                    radius: Theme.radius
                    color: press.containsMouse ? Theme.raised : "transparent"
                    border.width: parent.activeFocus ? 2 : 0
                    border.color: Theme.accent
                }

                Icon {
                    id: chevron

                    anchors.verticalCenter: parent.verticalCenter
                    size: 14
                    path: "M9 6l6 6-6 6"
                    color: Theme.muted
                    rotation: call.open ? 90 : 0
                    visible: root.body !== ""
                }

                // With nothing to open yet, whether it is still running.
                Rectangle {
                    visible: !chevron.visible
                    anchors.centerIn: chevron
                    width: 6
                    height: 6
                    radius: 3
                    color: root.status === "in_progress" ? Theme.accent : Theme.muted
                }

                Text {
                    id: name

                    anchors.verticalCenter: parent.verticalCenter
                    anchors.left: chevron.right
                    anchors.right: parent.right
                    anchors.leftMargin: 6
                    text: root.status === "failed" ? `${root.title} (failed)` : root.title
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    color: root.status === "failed" ? Theme.danger : Theme.muted
                    font.family: Theme.mono
                    font.pixelSize: Theme.small
                }

                MouseArea {
                    id: press

                    anchors.fill: parent
                    enabled: root.body !== ""
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: call.open = !call.open
                }
            }

            CodeBox {
                visible: call.open
                width: parent.width
                maximumHeight: 280
                text: root.body
            }
        }
    }
}
