pragma Singleton

import Quickshell
import Quickshell.Services.Mpris
import QtQuick
import qs.desk

// What plays media on this machine, and which app each player is.
Singleton {
    readonly property var all: Mpris.players.values.filter(p => p.canControl)

    // The player of an app, the one playing first when it has many.
    function of(app: string): MprisPlayer {
        const own = all.filter(p => [p.desktopEntry, p.identity].some(name => name && Apps.entry(name)?.id === app));
        return own.find(p => p.isPlaying) ?? own[0] ?? null;
    }
}
