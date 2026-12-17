import Quickshell.Services.Mpris
import QtQuick
import qs.controls
import qs.theme

// What a player has on, and its buttons: what a music app has beside its cover in the Dock.
Item {
    id: root

    required property MprisPlayer player
    // Whether it can be seen. The line stands still while it can't.
    property bool live: true

    // A player doesn't say how far it has come: it is asked, and only while someone can see the answer.
    Timer {
        running: root.live && root.player.isPlaying
        interval: 1000
        repeat: true
        triggeredOnStart: true
        onTriggered: root.player.positionChanged()
    }

    component Line: Label {
        width: parent.width
        // The same for any script, so that a change of song moves nothing.
        lineHeightMode: Text.FixedHeight
        lineHeight: 16
        height: 16
    }

    Column {
        x: 10
        y: (36 - height) / 2
        width: buttons.x - x - 6

        Line {
            strong: true
            text: root.player.trackTitle
        }

        Line {
            visible: text !== ""
            text: root.player.trackArtist
            color: Theme.muted
            font.pixelSize: 12
        }
    }

    // A click that just misses a button, or finds it unavailable, doesn't go on to open the app.
    MouseArea {
        anchors.fill: buttons
    }

    MediaButtons {
        id: buttons

        anchors.right: parent.right
        anchors.rightMargin: 6
        y: 3
        side: 26
        player: root.player
    }

    Rectangle {
        visible: root.player.lengthSupported && root.player.length > 0
        x: 10
        y: parent.height - 5
        width: parent.width - 20
        height: 3
        radius: 1.5
        color: Theme.track

        Rectangle {
            width: Math.max(0, Math.min(1, root.player.position / root.player.length)) * parent.width
            height: parent.height
            radius: parent.radius
            color: root.player.isPlaying ? Theme.accent : Theme.muted
            opacity: root.player.isPlaying ? 1 : 0.5
        }
    }
}
