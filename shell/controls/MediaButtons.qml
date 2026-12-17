import Quickshell.Services.Mpris
import QtQuick
import qs.theme

// Previous, play and next for a player. Play is the main one, and larger than the `side` of the others.
Row {
    id: root

    required property MprisPlayer player
    property real side: 30

    spacing: 2

    component Button: IconButton {
        anchors.verticalCenter: parent.verticalCenter
        implicitWidth: root.side
        implicitHeight: root.side
        radius: width / 2
        grid: 16
        size: Math.round(root.side / 2)
        solid: true
        tint: filled ? Theme.accentText : hovered || activeFocus ? Theme.text : Theme.muted
        opacity: enabled ? 1 : 0.4
    }

    Button {
        enabled: root.player?.canGoPrevious ?? false
        label: "Previous"
        path: Glyphs.previous
        onClicked: root.player.previous()
    }

    Button {
        implicitWidth: root.side + 6
        implicitHeight: root.side + 6
        filled: true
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
