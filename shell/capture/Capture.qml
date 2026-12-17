import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import qs.controls
import qs.desk
import qs.lock
import qs.notices
import qs.theme

// Pictures of the screen: all of it, or the part a drag picks. Each goes to the clipboard and to Pictures/Screenshots.
Scope {
    id: root

    // Where a part is being picked. The shade stays there, unseen, until the picture is taken: what lies under it
    // gets the cursor and the keyboard back only then, and so doesn't change before.
    property ShellScreen screen: null
    // From the choice until the picture is on disk.
    property bool taking: false

    function focused(): ShellScreen {
        return Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0];
    }

    // False when there is nothing to start: a picture is still being taken, or the screen is locked.
    function ready(): bool {
        if (taking || Locker.locked)
            return false;
        // The notice of the last picture has no place in the next one.
        Notices.popups.filter(n => n.appName === "Overworld").forEach(n => Notices.hide(n));
        return true;
    }

    function take(options: var): void {
        taking = true;
        shot.options = options;
        settle.start();
    }

    Binding {
        target: Desk
        property: "posing"
        value: root.screen !== null || root.taking
    }

    Connections {
        target: Locker

        function onLockedChanged(): void {
            root.screen = null;
        }
    }

    IpcHandler {
        target: "capture"

        function region(): void {
            if (root.ready())
                root.screen = root.focused();
        }

        function screen(): void {
            if (root.ready())
                root.take(["-o", root.focused().name]);
        }
    }

    // Waits for the shade and the last notice to leave the screen before the picture is taken.
    Timer {
        id: settle

        interval: 220
        onTriggered: shot.running = true
    }

    Process {
        id: shot

        property var options: []

        command: ["sh", "-c", 'folder="$(xdg-user-dir PICTURES)/Screenshots"; mkdir -p "$folder"; file="$folder/$(date +"%Y-%m-%d %H-%M-%S-%3N").png"; timeout 5 grim "$@" "$file" && printf %s "$file"', "sh", ...options]
        stdout: StdioCollector {
            onStreamFinished: {
                root.screen = null;
                root.taking = false;
                Quickshell.execDetached(["sh", "-c", 'if [ "$1" ]; then wl-copy --type image/png < "$1"; notify-send -a Overworld -i "$1" "Screenshot copied" "It is also in the Screenshots folder"; else notify-send -a Overworld "The screenshot failed"; fi', "sh", text]);
            }
        }
    }

    LazyLoader {
        active: root.screen !== null

        PanelWindow {
            id: shade

            property point from
            property rect hole
            property bool begun: false

            screen: root.screen
            color: "transparent"
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "overworld:capture"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

            anchors {
                top: true
                bottom: true
                left: true
                right: true
            }

            Shortcut {
                sequence: "Escape"
                enabled: !root.taking
                onActivated: root.screen = null
            }

            // The shade, in four parts around the hole.
            Repeater {
                model: [
                    Qt.rect(0, 0, shade.width, shade.hole.y),
                    Qt.rect(0, shade.hole.y + shade.hole.height, shade.width, shade.height - shade.hole.y - shade.hole.height),
                    Qt.rect(0, shade.hole.y, shade.hole.x, shade.hole.height),
                    Qt.rect(shade.hole.x + shade.hole.width, shade.hole.y, shade.width - shade.hole.x - shade.hole.width, shade.hole.height)
                ]

                Rectangle {
                    required property rect modelData

                    x: modelData.x
                    y: modelData.y
                    width: modelData.width
                    height: modelData.height
                    visible: !root.taking
                    color: "#80000000"
                }
            }

            Rectangle {
                visible: shade.hole.width > 0 && !root.taking
                x: shade.hole.x - 2
                y: shade.hole.y - 2
                width: shade.hole.width + 4
                height: shade.hole.height + 4
                color: "transparent"
                border.width: 2
                border.color: Theme.accent
            }

            // Over the Dock and its labels, which may be what the picture is of. A press goes through it.
            Rectangle {
                visible: !shade.begun && !root.taking
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 140
                width: hint.width + 32
                height: 36
                radius: 18
                color: Theme.background
                border.width: 1
                border.color: Theme.line

                Label {
                    id: hint

                    anchors.centerIn: parent
                    text: "Drag to pick a part, Esc to leave"
                }
            }

            MouseArea {
                anchors.fill: parent
                enabled: !root.taking
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                cursorShape: Qt.CrossCursor
                onPressed: event => {
                    shade.begun = true;
                    if (event.button === Qt.RightButton)
                        root.screen = null;
                    else
                        shade.from = Qt.point(event.x, event.y);
                }
                onPositionChanged: event => {
                    const x = Math.max(0, Math.min(width, event.x));
                    const y = Math.max(0, Math.min(height, event.y));
                    shade.hole = Qt.rect(Math.min(shade.from.x, x), Math.min(shade.from.y, y), Math.abs(x - shade.from.x), Math.abs(y - shade.from.y));
                }
                onReleased: {
                    const hole = shade.hole;
                    if (hole.width < 4 || hole.height < 4) {
                        shade.hole = Qt.rect(0, 0, 0, 0);
                        return;
                    }
                    root.take(["-g", `${Math.round(root.screen.x + hole.x)},${Math.round(root.screen.y + hole.y)} ${Math.round(hole.width)}x${Math.round(hole.height)}`]);
                }
            }
        }
    }
}
