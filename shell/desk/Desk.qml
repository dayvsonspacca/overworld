pragma Singleton

import Quickshell
import Quickshell.Hyprland
import QtQuick

// What the parts of the shell share: the one panel that is open, and where.
Singleton {
    id: root

    // "search", "controls", "calendar", "dock" or "tray" and the screen of the one whose menu it is, or none.
    property string panel
    property ShellScreen screen: Quickshell.screens[0] ?? null
    // No notice pops up, though all are kept.
    property bool quiet: false
    // A picture of the screen is being taken, so what is on it stays as it is: no panel opens or closes, no notice comes or goes.
    property bool posing: false

    function toggle(name: string): void {
        if (posing)
            return;
        if (panel === name) {
            close();
            return;
        }
        screen = Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0];
        panel = name;
    }

    function close(): void {
        panel = "";
    }
}
