import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.Notifications
import Quickshell.Wayland
import QtQuick
import qs.desk
import qs.theme

// Notices as they arrive, under the menu bar. A critical one stays until it is answered.
PanelWindow {
    screen: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0] ?? null
    visible: Notices.popups.length > 0
    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    implicitWidth: 352
    implicitHeight: Math.max(1, list.implicitHeight)
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "overworld:notices"

    anchors {
        top: true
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

        Repeater {
            model: ScriptModel {
                values: Notices.popups.slice(-4).reverse()
            }

            NoticeCard {
                id: card

                required property Notification modelData

                notice: modelData
                width: list.width
                border.width: 1
                border.color: Theme.edge

                NumberAnimation on x {
                    from: 40
                    to: 0
                    duration: 220
                    easing.type: Easing.OutQuint
                }

                Timer {
                    interval: card.modelData.expireTimeout > 0 ? Math.max(3000, card.modelData.expireTimeout) : 6000
                    running: !Desk.posing && !card.hovered && card.modelData.urgency !== NotificationUrgency.Critical
                    onTriggered: Notices.hide(card.modelData)
                }
            }
        }
    }
}
