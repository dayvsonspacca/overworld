import Quickshell
import Quickshell.Services.SystemTray
import QtQuick
import qs.controls
import qs.desk
import qs.theme

// The menu of an app in the bar.
Overlay {
    id: root

    property SystemTrayItem item: null
    // Where it starts, from the left.
    property real at: 0

    onItemChanged: if (!item && visible) Desk.close()

    // The bar stays in reach, so a click goes from one app's menu to the next.
    mask: Region {
        y: Theme.barHeight
        width: root.width
        height: root.height - Theme.barHeight
    }

    Item {
        id: space

        anchors.fill: parent
    }

    Loader {
        active: root.visible && root.item !== null
        focus: true

        sourceComponent: TrayPage {
            focus: true
            area: space
            menu: root.item?.menu ?? null
            startAt: root.at
            endAt: space.width - 8
            topAt: Theme.barHeight + 4
        }
    }
}
