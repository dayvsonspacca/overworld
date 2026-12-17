import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.Mpris
import Quickshell.Wayland
import QtQuick
import qs.controls
import qs.desk
import qs.system
import qs.theme

// Kept and open apps. It steps aside while the workspace has windows, and comes back for a cursor on the bottom edge.
PanelWindow {
    id: root

    required property ShellScreen modelData
    required property var chat

    readonly property HyprlandWorkspace workspace: Hyprland.monitorFor(modelData)?.activeWorkspace ?? null
    readonly property bool free: !workspace || workspace.toplevels.values.length === 0
    readonly property bool shown: free || pointed || linger.running || menu.visible
    // Picking a part of the screen covers the Dock and takes the cursor from it, but the Dock stays as it was for the picture.
    property bool held: false
    readonly property bool pointed: hover.hovered || held

    // Under the cursor the icons grow. Everything is worked out from where they lie at rest, which the growing doesn't change:
    // an icon that measured the cursor against its own moving place would grow, move, lose the cursor and start over.
    // The room each tile has beside its icon: an app that plays media has its buttons there.
    readonly property var players: [null, ...apps.map(app => Players.of(app.id))]
    // Each tile at rest: where it starts, counted from the first, and the room beside its icon.
    readonly property var rest: {
        let start = 0;
        return players.map(player => {
            const tile = {start, beside: player ? 92 : 0};
            start += 50 + tile.beside;
            return tile;
        });
    }
    readonly property int count: rest.length
    readonly property real restWidth: rest.reduce((width, tile) => width + 50 + tile.beside, 0)
    readonly property real restLeft: (width - restWidth) / 2
    // Where the cursor is or was last, and how far the growing has come, from 0 to 1.
    property real cursor: width / 2
    property real swell: over ? 1 : 0
    readonly property bool over: menu.visible || (pointed && Math.abs(cursor - width / 2) <= restWidth / 2 + 12)
    readonly property real reach: Math.max(0, Math.min(restWidth, cursor - restLeft))
    readonly property int reached: rest.filter(tile => tile.start <= reach).length - 1
    readonly property int hovered: pointed && over ? reached : -1

    readonly property var slots: {
        const growths = rest.map(tile => {
            const away = Math.abs(tile.start + 25 - reach) / 120;
            return 1 + (away < 1 ? 0.175 * swell * (1 + Math.cos(Math.PI * away)) : 0);
        });
        const wide = i => 44 * growths[i] + rest[i].beside + 6;

        // The point of the row under the cursor stays there, and the rest makes room around it.
        // Only the icon stretches: what is beside it keeps its size, and so its place under the cursor.
        const along = reach - rest[reached].start;
        const icon = 44 * growths[reached] + 3;
        let x = restLeft + reach - (along < 47 ? along / 47 * icon : icon + along - 47);
        for (let i = 0; i < reached; i++)
            x -= wide(i);

        return growths.map((growth, i) => {
            const slot = {x: x + 3, growth, beside: rest[i].beside, width: wide(i) - 6};
            x += wide(i);
            return slot;
        });
    }

    Connections {
        target: Desk

        function onPosingChanged(): void {
            if (Desk.posing) {
                root.held = hover.hovered || linger.running;
            } else {
                if (root.held && !hover.hovered)
                    linger.restart();
                root.held = false;
                menu.visible = false;
            }
        }
    }

    Behavior on swell {
        NumberAnimation { duration: 160; easing.type: Easing.OutCubic }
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
    implicitHeight: 150
    WlrLayershell.layer: WlrLayer.Top
    WlrLayershell.namespace: "overworld:dock"

    // As wide as the screen, so it never changes size while the Dock does.
    anchors {
        bottom: true
        left: true
        right: true
    }

    // The edge reaches past the Dock's sides, so it stays in while the Dock is up: a cursor there would lose the Dock it had just called.
    // The Dock stays in until it is all the way down, so a cursor can catch it as it leaves.
    mask: Region {
        item: edge

        Region {
            item: dock.rise > 0 ? area : null
        }
    }

    Item {
        id: edge

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        width: root.restWidth + 184
        height: 3
    }

    Item {
        id: area

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        width: root.restWidth + 24
        height: dock.height + 8
    }

    // Holds the Dock rather than lying behind it, where the tiles would take the cursor from it.
    Item {
        anchors.fill: parent

        HoverHandler {
            id: hover

            onPointChanged: if (hovered) root.cursor = point.position.x
            onHoveredChanged: hovered ? linger.stop() : linger.restart()
        }

        // A cursor that slips off for an instant doesn't send the Dock away.
        Timer {
            id: linger

            interval: 250
        }

        Rectangle {
            id: dock

            // 1 is up and 0 is out of sight.
            property real rise: root.shown ? 1 : 0

            x: root.slots[0].x - 15
            y: parent.height + 4 - (height + 12) * rise
            width: root.slots[root.count - 1].x + root.slots[root.count - 1].width + 15 - x
            height: 68
            radius: Theme.radiusPanel
            color: Theme.glass
            border.width: 1
            border.color: Theme.edge

            Behavior on rise {
                NumberAnimation { duration: 280; easing.type: Easing.OutCubic }
            }

            // The tiles' places are the window's.
            Item {
                x: -dock.x
                y: 12
                height: 44

                DockTile {
                    label: "Chat"
                    running: root.chat.visible
                    slot: root.slots[0]
                    hovered: root.hovered === 0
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

                        readonly property MprisPlayer player: root.players[index + 1] ?? null

                        label: player?.trackTitle ? [player.trackTitle, player.trackArtist].filter(text => text).join(" · ") : modelData.entry?.name ?? modelData.id
                        icon: Apps.icon(modelData.entry?.icon ?? modelData.id)
                        running: modelData.windows.length > 0
                        slot: root.slots[index + 1] ?? root.slots[0]
                        hovered: root.hovered === index + 1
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

                        beside: Loader {
                            active: tile.player !== null
                            x: 4
                            y: 8

                            sourceComponent: MediaButtons {
                                side: 28
                                player: tile.player
                            }
                        }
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
        anchor.rect.x: tile ? tile.x + tile.width / 2 - width / 2 : 0
        anchor.rect.y: root.height - dock.height - 16 - height
        implicitWidth: 200
        implicitHeight: options.implicitHeight + 12
        color: "transparent"

        HyprlandFocusGrab {
            active: menu.visible
            windows: [menu]
            onCleared: if (!Desk.posing) menu.visible = false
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
