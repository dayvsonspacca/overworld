import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.Notifications
import Quickshell.Wayland
import QtQuick
import qs.desk
import qs.theme

// Notices as they arrive, under the menu bar. A critical one stays until it is answered.
PanelWindow {
    id: root

    readonly property ShellScreen place: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0] ?? null
    // How far down they go, as last seen.
    property real reach: 0
    // A panel lies where the notices do, so they wait behind it and then have their whole time.
    readonly property bool covered: {
        if (Desk.screen !== place)
            return false;
        const panel = Desk.panel.split(" ")[0];
        // The search only reaches them on a small screen, and the Dock's menu when there are many on one.
        return ["controls", "calendar", "tray"].includes(panel) || (panel === "search" && place.width < 1360) || (panel === "dock" && reach > place.height - 290);
    }

    screen: place
    visible: Notices.popups.length > 0 && !covered
    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    implicitWidth: 352
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "overworld:notices"

    // As tall as the screen, so that the cards can move in it; only they take the cursor.
    mask: Region {
        item: list
    }

    anchors {
        top: true
        bottom: true
        right: true
    }

    margins {
        top: Theme.barHeight + 8
        right: 8
    }

    Column {
        id: list

        width: parent.width
        spacing: 8
        onHeightChanged: if (root.visible) root.reach = height

        move: Transition {
            NumberAnimation {
                property: "y"
                duration: 180
                easing.type: Easing.OutQuint
            }
        }

        Repeater {
            model: ScriptModel {
                // The newest first, though never in place of a critical one.
                values: {
                    const newest = [...Notices.popups].reverse();
                    return [...newest.filter(n => Notices.critical(n)), ...newest.filter(n => !Notices.critical(n))].slice(0, 4);
                }
            }

            NoticeCard {
                id: card

                required property Notification modelData
                // What ends it, once it has faded.
                property var end: null

                notice: modelData
                width: list.width
                border.width: 1
                opacity: end && !Desk.posing ? 0 : 1
                onOpacityChanged: if (end && opacity === 0) end()
                onDismissed: end = () => modelData.dismiss()
                onClicked: {
                    if (opens)
                        Notices.open(modelData);
                    end = () => Notices.hide(modelData);
                }

                Behavior on opacity {
                    NumberAnimation {
                        duration: 120
                    }
                }

                NumberAnimation on x {
                    from: 40
                    to: 0
                    duration: 220
                    easing.type: Easing.OutQuint
                }

                Timer {
                    interval: card.modelData.expireTimeout > 0 ? Math.max(3000, card.modelData.expireTimeout) : 6000
                    running: root.visible && !Desk.posing && !card.hovered && !card.critical
                    onTriggered: card.end = () => Notices.hide(card.modelData)
                }
            }
        }
    }
}
