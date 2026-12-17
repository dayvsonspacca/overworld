import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Wayland
import QtQuick
import qs.desk
import qs.theme

// Pictures of the screen: all of it, or the part a drag picks. Each goes to the clipboard and to Pictures/Screenshots.
Scope {
    id: root

    property ShellScreen screen: null
    readonly property string script: 'folder="$(xdg-user-dir PICTURES)/Screenshots"; mkdir -p "$folder"; file="$folder/$(date +"%Y-%m-%d %H-%M-%S").png"; if grim "$@" "$file"; then wl-copy --type image/png < "$file"; notify-send -a Overworld -i "$file" "Screenshot copied" "It is also in the Screenshots folder"; else notify-send -a Overworld "The screenshot failed"; fi'

    function focused(): ShellScreen {
        return Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0];
    }

    function shoot(options: var): void {
        Quickshell.execDetached(["sh", "-c", script, "sh", ...options]);
    }

    IpcHandler {
        target: "capture"

        function region(): void {
            Desk.close();
            Desk.posing = true;
            root.screen = root.focused();
        }

        function screen(): void {
            Desk.posing = true;
            root.screen = null;
            settle.options = ["-o", root.focused().name];
            settle.start();
        }
    }

    // Waits for the shade to leave the screen before the picture is taken.
    Timer {
        id: settle

        property var options

        interval: 120
        onTriggered: {
            root.shoot(options);
            pose.start();
        }
    }

    // The picture is taken by another program, which needs a moment to start.
    Timer {
        id: pose

        interval: 500
        onTriggered: Desk.posing = root.screen !== null
    }

    function cancel(): void {
        screen = null;
        Desk.posing = false;
    }

    LazyLoader {
        active: root.screen !== null

        PanelWindow {
            id: shade

            property point from
            property rect hole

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
                onActivated: root.cancel()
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
                    color: "#80000000"
                }
            }

            Rectangle {
                visible: shade.hole.width > 0
                x: shade.hole.x - 2
                y: shade.hole.y - 2
                width: shade.hole.width + 4
                height: shade.hole.height + 4
                color: "transparent"
                border.width: 2
                border.color: Theme.accent
            }

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                cursorShape: Qt.CrossCursor
                onPressed: event => {
                    if (event.button === Qt.RightButton)
                        root.cancel();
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
                    settle.options = ["-g", `${Math.round(root.screen.x + hole.x)},${Math.round(root.screen.y + hole.y)} ${Math.round(hole.width)}x${Math.round(hole.height)}`];
                    root.screen = null;
                    settle.start();
                }
            }
        }
    }
}
