import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.SystemTray
import Quickshell.Wayland
import QtQuick
import qs.controls
import qs.desk
import qs.system
import qs.theme

// The app in use on the left; the machine and the time on the right.
PanelWindow {
    id: root

    required property ShellScreen modelData

    readonly property HyprlandMonitor monitor: Hyprland.monitorFor(modelData)
    readonly property Toplevel window: {
        const active = ToplevelManager.activeToplevel;
        return active?.activated && monitor?.activeWorkspace?.toplevels.values.some(t => t.wayland === active) ? active : null;
    }

    // Many apps in the background would fill the bar: the ones past the fifth, and those that say they are idle, are tucked away.
    // In order of their ids, as they come in a new one each time the shell starts.
    readonly property var items: [...SystemTray.items.values].sort((a, b) => a.id.localeCompare(b.id))
    readonly property var awake: items.filter(item => item.status !== Status.Passive)
    readonly property var front: awake.length > 6 ? awake.filter((item, i) => i < 5 || item.status === Status.NeedsAttention) : awake
    readonly property var tucked: items.filter(item => !front.includes(item))
    property bool unfolded: false

    screen: modelData
    color: Theme.bar
    implicitHeight: Theme.barHeight
    WlrLayershell.namespace: "overworld:bar"

    anchors {
        top: true
        left: true
        right: true
    }

    // A menu leaves the bar in reach, so a click on its empty part closes it here.
    MouseArea {
        anchors.fill: parent
        onClicked: Desk.close()
    }

    Row {
        id: left

        anchors.verticalCenter: parent.verticalCenter
        x: 10
        spacing: 4

        BarItem {
            label: "Search"
            on: Desk.panel === "search"
            keys: "Super"
            onClicked: Desk.toggle("search")
            onHoveredChanged: tip.follow(this)

            Mark {
                anchors.verticalCenter: parent.verticalCenter
            }
        }

        Label {
            anchors.verticalCenter: parent.verticalCenter
            leftPadding: 4
            strong: true
            text: root.window ? (root.window.appId === "org.quickshell" ? "Overworld" : Apps.entry(root.window.appId)?.name ?? root.window.appId) : "Overworld"
        }

        Label {
            anchors.verticalCenter: parent.verticalCenter
            leftPadding: 6
            width: Math.max(0, Math.min(implicitWidth, root.width / 2 - 200, right.x - left.x - x - 24))
            visible: text !== ""
            text: root.window?.title ?? ""
        }
    }

    Row {
        id: right

        anchors.verticalCenter: parent.verticalCenter
        anchors.right: parent.right
        anchors.rightMargin: 10
        spacing: 4

        Repeater {
            model: ScriptModel {
                values: root.unfolded ? root.tucked : []
            }

            TrayItem {
                on: menu.visible && menu.item === modelData
                onAsked: menu.toggle(this)
                onHoveredChanged: tip.follow(this)
            }
        }

        BarItem {
            visible: root.tucked.length > 0
            label: root.unfolded ? "Show fewer apps" : `Show ${root.tucked.length} more`
            padding: 6
            onClicked: root.unfolded = !root.unfolded
            onHoveredChanged: tip.follow(this)

            Glyph {
                size: 12
                path: root.unfolded ? Glyphs.right : Glyphs.left
            }
        }

        Repeater {
            model: ScriptModel {
                values: root.front
            }

            TrayItem {
                on: menu.visible && menu.item === modelData
                onAsked: menu.toggle(this)
                onHoveredChanged: tip.follow(this)
            }
        }

        BarItem {
            label: "Controls"
            on: Desk.panel === "controls"
            keys: "Super+A"
            onClicked: Desk.toggle("controls")
            onHoveredChanged: tip.follow(this)
            onScrolled: delta => Sound.set(Math.max(0, Math.min(1, Sound.volume + (delta > 0 ? 0.05 : -0.05))))

            Glyph {
                visible: Desk.quiet
                path: Glyphs.quiet
            }

            Glyph {
                path: Net.glyph
            }

            Glyph {
                path: Sound.glyph
            }

            Row {
                visible: Battery.available
                spacing: 5

                Glyph {
                    path: Battery.glyph
                    color: Battery.low ? Theme.danger : Theme.text
                }

                Label {
                    text: `${Battery.percent}%`
                    color: Battery.low ? Theme.danger : Theme.text
                }
            }
        }

        BarItem {
            label: "Calendar"
            on: Desk.panel === "calendar"
            onClicked: Desk.toggle("calendar")
            onHoveredChanged: tip.follow(this)

            Label {
                text: Qt.formatDateTime(clock.date, "ddd MMM d  h:mm:ss AP")
                font.features: ({tnum: 1})
            }
        }
    }

    TrayMenu {
        id: menu

        function toggle(item: TrayItem): void {
            if (visible && menu.item === item.modelData) {
                Desk.close();
                return;
            }
            menu.item = item.modelData;
            at = item.mapToItem(null, 0, 0).x;
            Desk.screen = root.modelData;
            Desk.panel = panel;
        }

        // One for each screen's bar.
        panel: `tray ${root.modelData.name}`
    }

    Tip {
        id: tip

        anchor.window: root
    }

    SystemClock {
        id: clock

        precision: SystemClock.Seconds
    }
}
