import Quickshell
import QtQuick
import qs.controls
import qs.desk
import qs.theme

// A menu of an app, or a submenu, which is another of these beside it.
FocusScope {
    id: root

    required property Item area
    required property QsMenuHandle menu
    // Where it starts, or where it ends if it has no room there.
    required property real startAt
    required property real endAt
    required property real topAt

    property int current: -1
    property int opened: -1
    // Only a menu that takes long to come, or is empty, says so.
    property bool late: false

    readonly property var entries: opener.children.values.filter((entry, i, all) => !entry.isSeparator || (i > 0 && !all[i - 1].isSeparator && all.slice(i).some(e => !e.isSeparator)))
    readonly property bool indented: entries.some(entry => entry.buttonType !== QsMenuButtonType.None || entry.icon)
    readonly property real widest: {
        let width = 168;
        for (let i = 0; i < rows.count; i++)
            width = Math.max(width, rows.itemAt(i)?.implicitWidth ?? 0);
        return Math.min(width, 360);
    }

    signal entered
    signal back

    function open(index: int): void {
        wait.stop();
        opened = entries[index]?.hasChildren && entries[index].enabled ? index : -1;
    }

    function pick(index: int): void {
        const entry = entries[index];
        if (!entry?.enabled || entry.isSeparator)
            return;
        if (entry.hasChildren) {
            open(index);
            return;
        }
        entry.triggered();
        Desk.close();
    }

    function step(by: int): void {
        const count = entries.length;
        for (let i = 1; i <= count; i++) {
            const index = ((current < 0 && by < 0 ? 0 : current) + by * i + count * i) % count;
            if (entries[index].isSeparator || !entries[index].enabled)
                continue;
            current = index;
            const row = rows.itemAt(index);
            list.contentY = Math.max(row.y + row.height - list.height, Math.min(list.contentY, row.y));
            return;
        }
    }

    // Into the submenu, by the keyboard.
    function enter(): void {
        open(current);
        if (submenu.item) {
            submenu.item.forceActiveFocus();
            submenu.item.step(1);
        }
    }

    visible: entries.length > 0 || late
    width: widest + 12
    height: Math.min((entries.length ? column.height : 32) + 12, area.height - Theme.barHeight - 12)
    x: startAt + width <= area.width - 8 ? startAt : Math.max(8, endAt - width)
    y: Math.max(Theme.barHeight + 4, Math.min(topAt, area.height - 8 - height))

    Accessible.role: Accessible.PopupMenu
    Keys.onDownPressed: step(1)
    Keys.onUpPressed: step(-1)
    Keys.onRightPressed: enter()
    Keys.onLeftPressed: back()
    Keys.onReturnPressed: entries[current]?.hasChildren ? enter() : pick(current)
    Keys.onEnterPressed: entries[current]?.hasChildren ? enter() : pick(current)
    Keys.onSpacePressed: entries[current]?.hasChildren ? enter() : pick(current)

    QsMenuOpener {
        id: opener

        menu: root.menu
    }

    Timer {
        interval: 400
        running: true
        onTriggered: root.late = true
    }

    // Gives the cursor time to cross other rows on its way to the submenu.
    Timer {
        id: wait

        interval: 180
        onTriggered: root.open(root.current)
    }

    HoverHandler {
        onHoveredChanged: {
            if (!hovered)
                return;
            root.forceActiveFocus();
            root.entered();
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: Theme.radiusLarge
        color: Theme.background
        border.width: 1
        border.color: Theme.line

        // Keeps a click between the rows from closing the menu.
        MouseArea {
            anchors.fill: parent
        }

        Label {
            anchors.centerIn: parent
            visible: !root.entries.length
            color: Theme.muted
            text: "This app has no options"
        }

        Flickable {
            id: list

            anchors.fill: parent
            anchors.margins: 6
            contentHeight: column.height
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Column {
                id: column

                width: parent.width

                Repeater {
                    id: rows

                    model: ScriptModel {
                        values: root.entries
                    }

                    TrayRow {
                        required property int index

                        width: column.width
                        indented: root.indented
                        current: root.current === index
                        onPicked: root.pick(index)
                        onPointed: inside => {
                            if (inside) {
                                root.current = index;
                                wait.restart();
                            } else if (root.current === index && root.opened !== index && !Desk.posing) {
                                root.current = -1;
                            }
                        }
                    }
                }
            }
        }
    }

    Loader {
        id: submenu

        readonly property Item row: rows.itemAt(root.opened)

        parent: root.parent
        active: row !== null
        // By its address, as a component can't name itself.
        onActiveChanged: if (active) setSource("TrayPage.qml", {
            area: root.area,
            menu: root.entries[root.opened],
            startAt: root.x + root.width - 4,
            endAt: root.x + 4,
            topAt: root.y + row.y - list.contentY
        })
    }

    Connections {
        target: submenu.item

        function onEntered(): void {
            wait.stop();
            root.current = root.opened;
            root.entered();
        }

        function onBack(): void {
            root.opened = -1;
            root.forceActiveFocus();
        }
    }
}
