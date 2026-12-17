import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.SystemTray
import Quickshell.Wayland
import Quickshell.Widgets
import QtQuick
import qs.chat
import qs.controls
import qs.desk
import qs.system
import qs.theme

// The app in use on the left; the agent, the workspaces and the machine on the right.
PanelWindow {
    id: root

    required property ShellScreen modelData

    // Set by the shell, which owns the Chat's window.
    required property var chat

    readonly property HyprlandMonitor monitor: Hyprland.monitorFor(modelData)
    readonly property Toplevel window: {
        const active = ToplevelManager.activeToplevel;
        return active?.activated && monitor?.activeWorkspace?.toplevels.values.some(t => t.wayland === active) ? active : null;
    }

    screen: modelData
    color: Theme.bar
    implicitHeight: Theme.barHeight
    WlrLayershell.namespace: "overworld:bar"

    anchors {
        top: true
        left: true
        right: true
    }

    Row {
        id: left

        anchors.verticalCenter: parent.verticalCenter
        x: 10
        spacing: 4

        BarItem {
            label: "Search"
            on: Desk.panel === "search"
            onClicked: Desk.toggle("search")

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
            width: Math.min(implicitWidth, root.width / 2 - 200)
            visible: text !== ""
            text: root.window?.title ?? ""
        }
    }

    Row {
        anchors.verticalCenter: parent.verticalCenter
        anchors.right: parent.right
        anchors.rightMargin: 10
        spacing: 4

        BarItem {
            readonly property bool waiting: Chats.waiting

            label: "Chat"
            on: root.chat.visible
            onClicked: root.chat.toggle()

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: 8
                height: 8
                radius: 4
                color: Chats.waiting || Chats.working ? Theme.accent : "transparent"
                border.width: 1.5
                border.color: Chats.waiting || Chats.working ? Theme.accent : Theme.muted
            }

            Label {
                text: Chats.waiting ? "Claude is waiting" : Chats.working ? "Claude is working" : "Claude"
            }
        }

        Row {
            spacing: 0

            Repeater {
                model: Hyprland.workspaces.values.filter(w => w.id > 0 && w.monitor === root.monitor)

                BarItem {
                    required property HyprlandWorkspace modelData

                    label: `Workspace ${modelData.name}`
                    on: modelData.active
                    implicitWidth: 24
                    onClicked: modelData.activate()

                    Label {
                        text: modelData.name
                        color: modelData.urgent ? Theme.accent : Theme.text
                        font.features: ({tnum: 1})
                    }
                }
            }
        }

        Repeater {
            model: SystemTray.items

            MouseArea {
                id: item

                required property SystemTrayItem modelData

                anchors.verticalCenter: parent.verticalCenter
                width: 24
                height: 24
                acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
                Accessible.role: Accessible.Button
                Accessible.name: modelData.tooltipTitle || modelData.title || modelData.id
                onClicked: event => {
                    if (event.button === Qt.MiddleButton)
                        modelData.secondaryActivate();
                    else if (event.button === Qt.RightButton || modelData.onlyMenu)
                        modelData.hasMenu && modelData.display(root, mapToItem(null, 0, 0).x, root.height);
                    else
                        modelData.activate();
                }

                IconImage {
                    anchors.centerIn: parent
                    implicitSize: 16
                    source: item.modelData.icon
                }
            }
        }

        BarItem {
            label: "Controls"
            on: Desk.panel === "controls"
            onClicked: Desk.toggle("controls")
            onScrolled: up => Sound.set(Math.max(0, Math.min(1, Sound.volume + (up ? 0.05 : -0.05))))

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
            label: "Clock"
            onClicked: Desk.toggle("controls")

            Label {
                text: Qt.formatDateTime(clock.date, "ddd MMM d  h:mm AP")
                font.features: ({tnum: 1})
            }
        }
    }

    SystemClock {
        id: clock

        precision: SystemClock.Minutes
    }
}
