import Quickshell
import QtQuick
import qs.controls
import qs.theme

Rectangle {
    id: root

    property alias text: edit.text
    property int maximumHeight: 420

    implicitHeight: Math.min(edit.implicitHeight + 24, maximumHeight)
    radius: Theme.radius
    color: Theme.raised

    HoverHandler {
        id: hover
    }

    Flickable {
        id: scroll

        anchors.fill: parent
        anchors.margins: 12
        contentWidth: edit.implicitWidth
        contentHeight: edit.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        TextEdit {
            id: edit

            textFormat: TextEdit.PlainText
            readOnly: true
            selectByMouse: true
            color: Theme.text
            selectionColor: Theme.accent
            selectedTextColor: Theme.accentText
            font.family: Theme.mono
            font.pixelSize: Theme.small
        }
    }

    // Long lines fade out where there is more to scroll to.
    Rectangle {
        visible: !scroll.atXEnd
        anchors.right: parent.right
        anchors.rightMargin: 12
        y: 12
        width: 36
        height: scroll.height

        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: Qt.alpha(root.color, 0) }
            GradientStop { position: 1; color: root.color }
        }
    }

    TextButton {
        id: copy

        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 6
        implicitHeight: 26
        opacity: hover.hovered || activeFocus ? 1 : 0
        text: copied.running ? "Copied" : "Copy"
        onClicked: {
            Quickshell.clipboardText = root.text;
            copied.restart();
        }

        Rectangle {
            z: -1
            anchors.fill: parent
            radius: parent.radius
            color: Theme.background
        }
    }

    Timer {
        id: copied

        interval: 1500
    }
}
