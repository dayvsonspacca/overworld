import QtQuick
import qs.controls
import qs.theme

// The month, under the time.
Overlay {
    id: root

    panel: "calendar"
    onVisibleChanged: {
        month.offset = 0;
        // Not on what Tab left it the last time.
        month.forceActiveFocus();
    }

    Glass {
        anchors.right: parent.right
        anchors.rightMargin: 8
        y: Theme.barHeight + 8
        width: 312
        height: month.implicitHeight

        Calendar {
            id: month

            width: parent.width
            color: "transparent"
        }
    }
}
