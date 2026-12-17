import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland
import QtQuick
import qs.controls
import qs.desk
import qs.system
import qs.theme

// The level a key has just changed, for a moment.
PanelWindow {
    id: root

    property string path
    property real level
    // Nothing shows for the values read as the shell starts.
    property bool ready: false

    function show(path: string, level: real): void {
        if (!ready || Desk.posing || Desk.panel === "controls")
            return;
        root.path = path;
        root.level = level;
        visible = true;
        moment.restart();
    }

    screen: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0] ?? null
    visible: false
    color: "transparent"
    exclusionMode: ExclusionMode.Ignore
    implicitWidth: 240
    implicitHeight: 48
    anchors.bottom: true
    margins.bottom: 100
    mask: Region {}
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "overworld:level"

    Connections {
        target: Sound

        function onVolumeChanged(): void {
            root.show(Sound.glyph, Sound.volume);
        }

        function onMutedChanged(): void {
            root.show(Sound.glyph, Sound.muted ? 0 : Sound.volume);
        }
    }

    Connections {
        target: Brightness

        function onLevelChanged(): void {
            root.show(Glyphs.sun, Brightness.level);
        }
    }

    Timer {
        interval: 2000
        running: true
        onTriggered: root.ready = true
    }

    Timer {
        id: moment

        interval: 1400
        running: root.visible && !Desk.posing
        onTriggered: root.visible = false
    }

    Glass {
        anchors.fill: parent

        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            x: 16
            size: 18
            path: root.path
        }

        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            x: 48
            width: parent.width - x - 20
            height: 8
            radius: 4
            color: Theme.track

            Rectangle {
                width: parent.width * Math.max(0, Math.min(1, root.level))
                height: parent.height
                radius: 4
                color: Theme.accent
            }
        }
    }
}
