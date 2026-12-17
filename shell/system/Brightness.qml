pragma Singleton

import Quickshell
import Quickshell.Io
import QtQuick

Singleton {
    id: root

    property string device
    readonly property bool available: device !== "" && max > 0
    readonly property real max: Number(maximum.text()) || 0
    readonly property real level: max ? Number(current.text()) / max : 0

    function set(level: real): void {
        Quickshell.execDetached(["brightnessctl", "-q", "set", `${Math.round(Math.max(0.01, level) * 100)}%`]);
    }

    Process {
        running: true
        command: ["sh", "-c", "ls /sys/class/backlight | head -n 1"]
        stdout: StdioCollector {
            onStreamFinished: root.device = text.trim()
        }
    }

    FileView {
        id: maximum

        path: root.device ? `/sys/class/backlight/${root.device}/max_brightness` : ""
    }

    FileView {
        id: current

        path: root.device ? `/sys/class/backlight/${root.device}/brightness` : ""
        watchChanges: true
        onFileChanged: reload()
    }
}
