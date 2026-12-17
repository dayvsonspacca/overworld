pragma Singleton

import Quickshell
import Quickshell.Hyprland
import QtQuick

// What the parts of the shell share: the one panel that is open, and where.
Singleton {
    id: root

    // "search", "controls", "calendar" or none.
    property string panel
    property ShellScreen screen: Quickshell.screens[0] ?? null
    // No notice pops up, though all are kept.
    property bool quiet: false

    function toggle(name: string): void {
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
