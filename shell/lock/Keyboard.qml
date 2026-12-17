import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import QtQuick

// What can make a right password come out wrong. It is asked only when it may have changed, never waited for,
// and nothing is known if Hyprland doesn't answer.
Scope {
    id: root

    property bool watching: false
    property bool caps: false
    // The short name of the one in use, such as "BR". Empty if there is no other.
    property string layout

    function read(): void {
        devices.running = true;
    }

    onWatchingChanged: if (watching) read()

    Connections {
        target: Hyprland
        enabled: root.watching

        function onRawEvent(event: HyprlandEvent): void {
            if (event.name === "activelayout")
                root.read();
        }
    }

    Process {
        id: devices

        command: ["timeout", "2", "hyprctl", "devices", "-j"]
        stdout: StdioCollector {
            onStreamFinished: {
                let keyboard = null;
                try {
                    keyboard = JSON.parse(text).keyboards.find(k => k.main);
                } catch (error) {}
                const layouts = keyboard?.layout?.split(",") ?? [];
                root.caps = keyboard?.capsLock ?? false;
                root.layout = layouts.length > 1 ? layouts[keyboard.active_layout_index]?.toUpperCase() ?? "" : "";
            }
        }
    }
}
