pragma Singleton

import Quickshell
import Quickshell.Services.Mpris
import QtQuick
import qs.desk

// What plays media on this machine, and which app each player is.
Singleton {
    readonly property var all: Mpris.players.values.filter(p => p.canControl)

    // Whether an app is for music. One that also shows video isn't.
    function music(entry: DesktopEntry): bool {
        const has = name => entry?.categories.includes(name) ?? false;
        return (has("Audio") || has("Music")) && !has("Video");
    }

    // The player of an app that has a track on, the one playing first when it has many.
    function of(app: string): MprisPlayer {
        const own = all.filter(p => p.trackTitle && [p.desktopEntry, p.identity].some(name => name && Apps.entry(name)?.id === app));
        return own.find(p => p.isPlaying) ?? own[0] ?? null;
    }
}
