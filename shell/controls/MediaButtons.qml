import Quickshell.Services.Mpris
import QtQuick

// Previous, play and next for a player.
Row {
    id: root

    required property MprisPlayer player
    property real side: 32

    component Button: IconButton {
        implicitWidth: root.side
        implicitHeight: root.side
        grid: 16
        size: root.side / 2 - 1
        opacity: enabled ? 1 : 0.4
    }

    Button {
        enabled: root.player?.canGoPrevious ?? false
        label: "Previous"
        path: Glyphs.previous
        onClicked: root.player.previous()
    }

    Button {
        enabled: root.player?.canTogglePlaying ?? false
        label: root.player?.isPlaying ? "Pause" : "Play"
        path: root.player?.isPlaying ? Glyphs.pause : Glyphs.play
        onClicked: root.player.togglePlaying()
    }

    Button {
        enabled: root.player?.canGoNext ?? false
        label: "Next"
        path: Glyphs.next
        onClicked: root.player.next()
    }
}
