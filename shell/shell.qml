//@ pragma Env QT_QPA_PLATFORMTHEME=xdgdesktopportal
// The theme follows the system between light and dark through the portal, which Qt only asks when told to.
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import qs.bar
import qs.capture
import qs.chat
import qs.machine
import qs.desk
import qs.dock
import qs.lock
import qs.notices
import qs.osd
import qs.search

ShellRoot {
    Variants {
        model: Quickshell.screens

        Scope {
            id: screen

            required property ShellScreen modelData

            Wallpaper {
                modelData: screen.modelData
            }

            MenuBar {
                modelData: screen.modelData
            }

            Dock {
                modelData: screen.modelData
            }
        }
    }

    ChatWindow {
        id: chatWindow
    }

    Search {
        chat: chatWindow
    }

    Controls {}

    CalendarPanel {}

    Toasts {}

    Osd {}

    Capture {}

    Lock {}

    // Super, pressed and let go on its own.
    GlobalShortcut {
        appid: "overworld"
        name: "search"
        onReleased: Desk.toggle("search")
    }

    IpcHandler {
        target: "panel"

        function toggle(name: string): void {
            Desk.toggle(name);
        }

        function close(): void {
            Desk.close();
        }
    }
}
