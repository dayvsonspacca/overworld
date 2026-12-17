pragma Singleton

import Quickshell
import Quickshell.Hyprland
import QtQuick
import qs.lock

Singleton {
    function suspend(): void {
        Locker.lock();
        Quickshell.execDetached(["systemctl", "suspend"]);
    }

    function restart(): void {
        Quickshell.execDetached(["systemctl", "reboot"]);
    }

    function shutDown(): void {
        Quickshell.execDetached(["systemctl", "poweroff"]);
    }

    function logOut(): void {
        Hyprland.dispatch("hl.dsp.exit()");
    }
}
