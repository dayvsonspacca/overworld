pragma Singleton

import Quickshell
import Quickshell.Services.Pipewire
import QtQuick
import qs.controls

Singleton {
    id: root

    readonly property PwNode sink: Pipewire.defaultAudioSink
    readonly property bool available: sink?.audio !== undefined && sink?.audio !== null
    readonly property real volume: sink?.audio?.volume ?? 0
    readonly property bool muted: sink?.audio?.muted ?? false
    readonly property string glyph: muted || volume === 0 ? Glyphs.muted : volume < 0.5 ? Glyphs.volumeLow : Glyphs.volume

    function set(volume: real): void {
        if (!available)
            return;
        sink.audio.muted = false;
        sink.audio.volume = volume;
    }

    function toggleMute(): void {
        if (available)
            sink.audio.muted = !muted;
    }

    PwObjectTracker {
        objects: [root.sink]
    }
}
