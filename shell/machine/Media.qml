import Quickshell.Services.Mpris
import QtQuick
import qs.controls
import qs.theme

Card {
    id: root

    readonly property MprisPlayer player: Mpris.players.values.find(p => p.isPlaying) ?? Mpris.players.values.find(p => p.trackTitle) ?? null

    visible: player !== null

    Row {
        width: parent.width
        spacing: 10

        Rectangle {
            width: 40
            height: 40
            radius: 10
            color: Theme.accent
            clip: true

            Glyph {
                anchors.centerIn: parent
                path: Glyphs.note
                color: Theme.accentText
            }

            Image {
                anchors.fill: parent
                // Only a cover already on this machine: the player picks the address.
                source: root.player?.trackArtUrl.startsWith("file://") ? root.player.trackArtUrl : ""
                sourceSize: Qt.size(96, 96)
                fillMode: Image.PreserveAspectCrop
            }
        }

        Column {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - 160

            Label {
                width: parent.width
                strong: true
                text: root.player?.trackTitle ?? ""
            }

            Label {
                width: parent.width
                text: root.player?.trackArtist || root.player?.identity || ""
                color: Theme.muted
            }
        }

        Row {
            anchors.verticalCenter: parent.verticalCenter

            IconButton {
                grid: 16
                size: 15
                label: "Previous"
                path: Glyphs.previous
                onClicked: root.player.previous()
            }

            IconButton {
                grid: 16
                size: 15
                label: root.player?.isPlaying ? "Pause" : "Play"
                path: root.player?.isPlaying ? Glyphs.pause : Glyphs.play
                onClicked: root.player.togglePlaying()
            }

            IconButton {
                grid: 16
                size: 15
                label: "Next"
                path: Glyphs.next
                onClicked: root.player.next()
            }
        }
    }
}
