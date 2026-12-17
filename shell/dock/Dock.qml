import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland
import QtQuick
import qs.controls
import qs.desk
import qs.theme

// Kept and open apps. It steps aside while the workspace has windows, and comes back for a cursor on the bottom edge.
PanelWindow {
    id: root

    required property ShellScreen modelData
    required property var chat

    readonly property HyprlandWorkspace workspace: Hyprland.monitorFor(modelData)?.activeWorkspace ?? null
    readonly property bool free: !workspace || workspace.toplevels.values.length === 0
    readonly property bool shown: free || hover.hovered || menu.visible
    readonly property int hovered: {
        for (let i = 0; i < tiles.count; i++)
            if (tiles.itemAt(i)?.hovered)
                return i;
        return -1;
    }

    // Kept apps in their order, then the open ones that aren't kept.
    readonly property var apps: {
        const open = {};
        const order = [];
        for (const window of ToplevelManager.toplevels.values) {
            if (window.appId === "org.quickshell")
                continue;
            const entry = Apps.entry(window.appId);
            const id = entry?.id ?? window.appId;
            if (!open[id]) {
                open[id] = [];
                order.push(id);
            }
            open[id].push(window);
        }
        const kept = Pins.apps.filter(id => Apps.entry(id));
        return [...kept, ...order.filter(id => !kept.includes(id))].map(id => ({id, entry: Apps.entry(id), windows: open[id] ?? [], kept: kept.includes(id)}));
    }

    screen: modelData
    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    implicitWidth: Math.min(modelData.width, Math.max(400, dock.width + 160))
    implicitHeight: 150
    WlrLayershell.layer: WlrLayer.Top
    WlrLayershell.namespace: "overworld:dock"

    anchors.bottom: true

    // The edge reaches past the Dock's sides, so it stays in while the Dock is up: a cursor there would lose the Dock it had just called.
    mask: Region {
        item: edge

        Region {
            item: root.shown ? area : null
        }
    }

    Item {
        id: edge

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        width: parent.width
        height: 3
    }

    Item {
        id: area

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        width: dock.width
        height: dock.height + 8
    }

    // Holds the Dock rather than lying behind it, where the tiles would take the cursor from it.
    Item {
        anchors.fill: parent

        HoverHandler {
            id: hover
        }

        Rectangle {
            id: dock

            anchors.horizontalCenter: parent.horizontalCenter
            y: root.shown ? parent.height - height - 8 : parent.height + 4
            width: row.width + 24
            height: 68
            radius: Theme.radiusPanel
            color: Theme.glass
            border.width: 1
            border.color: Theme.edge

            Behavior on y {
                NumberAnimation { duration: 240; easing.type: Easing.OutQuint }
            }

            Row {
                id: row

                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 12
                spacing: 6

                DockTile {
                    label: "Chat"
                    running: root.chat.visible
                    near: root.hovered === 0
                    onPicked: root.chat.toggle()

                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: 2
                        radius: 10
                        color: Theme.accent

                        Glyph {
                            anchors.centerIn: parent
                            size: 24
                            path: Glyphs.chat
                            color: Theme.accentText
                        }
                    }
                }

                Repeater {
                    id: tiles

                    model: ScriptModel {
                        values: root.apps
                        objectProp: "id"
                    }

                    DockTile {
                        id: tile

                        required property var modelData
                        required property int index

                        label: modelData.entry?.name ?? modelData.id
                        icon: Apps.icon(modelData.entry?.icon ?? modelData.id)
                        running: modelData.windows.length > 0
                        near: root.hovered >= 0 && Math.abs(root.hovered - index) === 1
                        onPicked: {
                            const windows = modelData.windows;
                            if (!windows.length)
                                Apps.launch(modelData.entry);
                            else
                                // The next window after the one in use, so clicks walk through them.
                                windows[(windows.findIndex(w => w.activated) + 1) % windows.length].activate();
                        }
                        onAnother: Apps.launch(modelData.entry)
                        onAsked: menu.open(tile)
                    }
                }
            }
        }
    }

    PopupWindow {
        id: menu

        property DockTile tile: null
        readonly property var app: tile?.modelData ?? null

        function open(tile: DockTile): void {
            menu.tile = tile;
            visible = true;
        }

        function choose(act: var): void {
            visible = false;
            act();
        }

        anchor.window: root
        anchor.rect.x: tile ? tile.mapToItem(null, tile.width / 2, 0).x - width / 2 : 0
        anchor.rect.y: root.height - dock.height - 16 - height
        implicitWidth: 200
        implicitHeight: options.implicitHeight + 12
        color: "transparent"

        HyprlandFocusGrab {
            active: menu.visible
            windows: [menu]
            onCleared: menu.visible = false
        }

        Rectangle {
            anchors.fill: parent
            radius: Theme.radiusLarge
            color: Theme.background
            border.width: 1
            border.color: Theme.line

            Column {
                id: options

                anchors.centerIn: parent
                width: parent.width - 12

                MenuRow {
                    visible: menu.app?.entry ?? false
                    text: menu.app?.windows.length ? "New window" : "Open"
                    onClicked: menu.choose(() => Apps.launch(menu.app.entry))
                }

                MenuRow {
                    visible: menu.app?.entry ?? false
                    text: menu.app?.kept ? "Remove from Dock" : "Keep in Dock"
                    onClicked: menu.choose(() => Pins.toggle(menu.app.id))
                }

                MenuRow {
                    visible: menu.app?.windows.length > 0
                    text: menu.app?.windows.length > 1 ? `Close ${menu.app.windows.length} windows` : "Close"
                    onClicked: menu.choose(() => menu.app.windows.forEach(w => w.close()))
                }
            }
        }
    }
}
