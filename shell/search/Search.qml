import Quickshell
import QtQuick
import qs.controls
import qs.desk
import qs.dock
import qs.theme

// Opens an app, or hands what was typed to the Chat. Ctrl+Return asks whatever is selected.
Overlay {
    id: root

    required property var chat

    readonly property string query: input.text.trim()
    readonly property var apps: query ? Apps.search(query).slice(0, 6) : Pins.apps.map(id => Apps.entry(id)).filter(e => e).slice(0, 6)
    readonly property int count: apps.length + (query ? 1 : 0)
    property int selected: 0
    // Where the cursor was last seen. Rows that come up under one that rests don't take the selection from the first.
    property var pointer: null

    function ask(): void {
        if (!query)
            return;
        const message = query;
        Desk.close();
        chat.ask(message);
    }

    function point(index: int, at: point): void {
        if (pointer && (at.x !== pointer.x || at.y !== pointer.y))
            selected = index;
        pointer = at;
    }

    function run(index: int): void {
        if (index < apps.length) {
            const app = apps[index];
            Desk.close();
            Apps.launch(app);
        } else {
            ask();
        }
    }

    panel: "search"
    onVisibleChanged: {
        input.text = "";
        selected = 0;
        pointer = null;
        if (visible)
            input.forceActiveFocus();
    }
    onQueryChanged: selected = 0

    Glass {
        anchors.horizontalCenter: parent.horizontalCenter
        y: parent.height * 0.21
        width: Math.min(640, parent.width - 48)
        height: 60 + (root.count ? list.height + 17 : 0)

        Glyph {
            anchors.verticalCenter: input.verticalCenter
            x: 22
            size: 20
            path: Glyphs.search
        }

        TextInput {
            id: input

            x: 56
            width: parent.width - 76
            height: 60
            verticalAlignment: TextInput.AlignVCenter
            clip: true
            color: Theme.text
            selectionColor: Theme.accent
            selectedTextColor: Theme.accentText
            font.family: Theme.sans
            font.pixelSize: 20

            Accessible.name: "Search or ask"
            Keys.onDownPressed: root.selected = (root.selected + 1) % Math.max(1, root.count)
            Keys.onUpPressed: root.selected = (root.selected - 1 + root.count) % Math.max(1, root.count)
            Keys.onReturnPressed: event => event.modifiers & Qt.ControlModifier ? root.ask() : root.run(root.selected)
            Keys.onEnterPressed: event => event.modifiers & Qt.ControlModifier ? root.ask() : root.run(root.selected)

            Label {
                anchors.verticalCenter: parent.verticalCenter
                visible: !input.text && !input.preeditText
                text: "Search or ask"
                color: Theme.muted
                font.pixelSize: 20
            }
        }

        Rectangle {
            visible: root.count > 0
            x: 12
            y: 60
            width: parent.width - 24
            height: 1
            color: Theme.edge
        }

        Column {
            id: list

            x: 8
            y: 69
            width: parent.width - 16

            Repeater {
                model: root.count

                Rectangle {
                    id: row

                    required property int index
                    readonly property DesktopEntry app: root.apps[index] ?? null
                    readonly property bool on: root.selected === index

                    width: list.width
                    height: 46
                    radius: Theme.radiusLarge
                    color: on ? Theme.accent : "transparent"

                    Accessible.role: Accessible.ListItem
                    Accessible.name: name.text

                    AppIcon {
                        visible: row.app !== null
                        anchors.verticalCenter: parent.verticalCenter
                        x: 12
                        side: 28
                        source: row.app ? Apps.icon(row.app.icon) : ""
                    }

                    Glyph {
                        visible: row.app === null
                        anchors.verticalCenter: parent.verticalCenter
                        x: 16
                        size: 20
                        path: Glyphs.chat
                        color: name.color
                    }

                    Label {
                        id: name

                        anchors.verticalCenter: parent.verticalCenter
                        x: 54
                        width: parent.width - x - (row.app ? 46 : 100)
                        text: row.app?.name ?? `Ask “${root.query}”`
                        color: row.on ? Theme.accentText : Theme.text
                        font.pixelSize: Theme.body
                    }

                    Glyph {
                        visible: row.on
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        path: Glyphs.enter
                        color: Theme.accentText
                    }

                    Label {
                        visible: !row.on && !row.app
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        text: "Ctrl+Enter"
                        color: Theme.muted
                    }

                    MouseArea {
                        anchors.fill: parent
                        hoverEnabled: true
                        onPositionChanged: event => root.point(row.index, mapToItem(null, event.x, event.y))
                        onClicked: root.run(row.index)
                    }
                }
            }
        }
    }
}
