pragma Singleton

import Quickshell
import Quickshell.Io
import QtQuick

// Warmer colors on the screen while it is on.
Singleton {
    id: root

    property bool on: false

    Process {
        // Day and night at nearly one temperature, so the hour doesn't matter.
        command: ["wlsunset", "-t", "4000", "-T", "4001", "-S", "06:00", "-s", "18:00"]
        running: root.on
        onExited: root.on = false
    }
}
